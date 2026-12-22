//! Staged timeline rendering for `single.rs`.
//!
//! Splits `render_with` into typed per-column stages (boundary evaluation, dot
//! qualification, return/release/write/construction notes, site-anchor layout,
//! lane-span strokes, fork/join geometry, run flushing, floating-dot folding),
//! per-body margin/unhomed stages, and post-body homing and finalization.

#[path = "projected.rs"]
mod projected;
#[path = "staged_inputs.rs"]
mod staged_inputs;
#[path = "assertions.rs"]
mod assertions;

#[path = "departures.rs"]
mod departures;
#[path = "bindings.rs"]
mod bindings;
#[path = "guard_exit.rs"]
mod guard_exit;
#[path = "split_joins.rs"]
mod split_joins;
#[path = "reference_ends.rs"]
mod reference_ends;

use super::*;
use crate::facts::draw_model::sites::{FlowRole, SiteId, SiteOrigin};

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
    for (&hash, timeline) in &vd.timelines {
        render_timeline_column(&mut rs, hash, timeline);
    }
    let y_of_fn = |row: usize| rs.display.get(&ModelRow(row)).map(|&SvgRow(r)| (r, get_y_axis_pos(r)));
    let mut arrows = model_arrow_events(
        rs.bodies,
        rs.vd,
        &rs.layout_cols,
        &y_of_fn,
        &rs.col_dots,
        &rs.site_dots,
        &mut rs.rctx.contract,
    );
    if crate::text_oracle::v2::enabled() {
        staged_inputs::place(&mut rs, &mut arrows);
    }
    if let Some(slot) = plan_out {
        *slot = Some(PlannedArrows {
            events: arrows.events,
            ends: arrows.ends,
            end_ys: arrows.end_ys,
            arm_tracks: arrows.arm_tracks,
            instances: arrows.instances,
            dots: rs.pending_dots.into_iter().map(|d| (d.hash, d.x, d.y, d.row)).collect(),
        });
        return (0, rs.width);
    }
    let mut logo_notes = std::mem::take(&mut arrows.logo_notes);
    let mut unplaced: Vec<Unplaced<'_>> = Vec::new();
    for body in rs.bodies {
        collect_body_margin_and_unhomed(&mut rs, body, &arrows, &mut logo_notes, &mut unplaced);
    }
    home_unplaced_statements(&mut rs, &arrows, &mut logo_notes, unplaced);
    attach_body_supplemental_notes(&mut rs);
    finalize_dots_and_render_arrows(rs, arrows, logo_notes)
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
    body_cols: BodyColumns<'a>,
    svg_rows: &'a SvgRows,
    display: BTreeMap<ModelRow, SvgRow>,
    source_to_panel: BTreeMap<usize, usize>,
    layout_cols: BodyColumns<'a>,
    rctx: &'a mut RenderCtx,
    bottom: i64,
    painted: PaintedMarks,
    col_dots: BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn, i64), Vec<(i64, i64)>>,
    site_dots: SiteDots,
    col_lanes: BTreeMap<u64, BTreeSet<i64>>,
    arrow_lanes: BTreeMap<u64, BTreeSet<i64>>,
    pending_dots: Vec<SingleDot>,
    pending_strokes: Vec<PendingStroke>,
    exit_folds: Vec<ExitFold>,
    floating_ends: Vec<(rustc_hir::def_id::DefIndex, usize, String, Vec<(String, LineMeta)>, MarkIdentity)>,
    stated_cleanup: std::cell::RefCell<BTreeSet<EffectId>>,
    stated_staged: std::cell::RefCell<StatedStaged>,
    noted_regions: BTreeSet<(rustc_hir::def_id::DefIndex, (usize, usize))>,
    strokes: Vec<((f64, f64), (f64, f64))>,
    phase_maps: BTreeMap<u32, (BTreeMap<SiteId, Vec<SiteId>>, BTreeMap<SiteId, Vec<SiteId>>)>,
    /// d46r1: the marks made for statements whose subject has no column
    /// and whose call or return the drawing has no mark of
    /// (`OwnMark`), with what each stands for: its body, its call's
    /// MIR location (none for a return mark), and the source row for
    /// line references when another statement shares this mark.
    own_marks: Vec<(rustc_hir::def_id::DefIndex, Option<Location>, usize, crate::svg_generator::svg_frontend::statement::OwnMark, MarkIdentity)>,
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
        let body_cols = BodyColumns::from_registration(vd);
        let svg_rows = vd.svg_rows();
        let display = svg_rows.first_svg_rows();
        let source_to_panel: BTreeMap<usize, usize> = display.iter()
            .map(|(line, row)| (line.0, svg_rows.panel_line(*row).0)).collect();
        let layout_cols = BodyColumns::from_layout(vd, layout);
        Self {
            bodies, output, vd, layout, registry, width, plan_only,
            body_cols, svg_rows, display, source_to_panel, layout_cols, rctx,
            bottom: 0,
            painted: PaintedMarks::default(),
            col_dots: BTreeMap::new(),
            site_dots: BTreeMap::new(),
            col_lanes: BTreeMap::new(),
            arrow_lanes: BTreeMap::new(),
            pending_dots: Vec::new(),
            pending_strokes: Vec::new(),
            exit_folds: Vec::new(),
            floating_ends: Vec::new(),
            stated_cleanup: Default::default(),
            stated_staged: Default::default(),
            noted_regions: BTreeSet::new(),
            strokes: Vec::new(),
            phase_maps: BTreeMap::new(),
            own_marks: Vec::new(),
        }
    }

    fn y_of(&self, line: usize) -> Option<(usize, i64)> {
        self.display.get(&ModelRow(line)).map(|&SvgRow(row)| (row, get_y_axis_pos(row)))
    }

    fn source_line(&self, row: usize) -> usize {
        self.svg_rows.model_row(SvgRow(row)).0
    }
}

/// Read-only per-column metadata passed through all column-rendering stages.
struct ColCtx<'a> {
    guard_exit: Option<guard_exit::Port>,
    hash: u64,
    data: &'a TimelineColumnData,
    body: &'a SingleBody,
    place: &'a crate::facts::draw_model::PlaceModel,
    rap: &'a ResourceAccessPoint,
    plan: &'a BTreeMap<BranchId, PlaceBranch>,
    forked: BTreeSet<&'a BranchId>,
    edge_stub_ends: BTreeSet<(Leg, usize)>,
    recording: bool,
    body_ix: u32,
    census: bool,
}

impl<'a> ColCtx<'a> {
    // On jumps the Box itself can keep its allocation without
    // granting access to its payload. Do not conflate a nested
    // part-move with a move of the complete pointee.
    fn empty_box(&self, vd: &VisualizationData, state: &Permission) -> bool {
        let typed = &self.body.model.sites.places[self.place.place_ix.0 as usize].typed;
        crate::text_oracle::v2::enabled()
            && state.partial && state.init == crate::facts::table::Init::Partly
            && vd.state_table.is_box(self.body.function, typed)
            && matches!(typed.as_slice(), [p] if self.body.flow.only_referent_moves(p))
    }

    fn fork_x(&self, anchors: &SiteLayout, parent: &Leg, key: &BranchId) -> f64 {
        self.guard_exit.as_ref().and_then(|p| p.fork_x(key)).unwrap_or_else(|| anchors.x_of(parent))
    }

    fn dot_x(&self, anchors: &SiteLayout, lane: &Leg, mark: &Option<(bool, BranchId)>) -> f64 {
        match mark {
            Some((false, key)) => self.fork_x(anchors, lane, key),
            _ => anchors.x_of(lane),
        }
    }

    fn deferred(&self, key: &BranchId) -> bool {
        self.plan.get(key).is_some_and(|b| b.deferred)
    }

    fn lane_at(&self, leg: &Leg, row: usize) -> Leg {
        lane_of(self.plan, leg, row, true)
    }

    fn text_lane_at(&self, leg: &Leg, row: usize) -> Leg {
        crate::facts::draw_model::division_lane_of(self.plan, leg, row)
    }

    fn skipped(&self, b: &ModelBoundary, why: &str) {
        if self.census {
            let mut id = MarkIdentity::default();
            id.boundary(&self.body.model, b);
            let tokens = if id.effects.is_empty() { vec![format!("structure:{}", b.structure)] } else { id.effect_tokens() };
            for t in tokens {
                eprintln!("RV3_ORIGIN\t{}\t{}\t{}\t{}\t{t}\tskipped:{why}\t{}", self.body.model.function, self.rap.name(), b.row, b.leg, sites_token(self.body_ix, &b.sites));
            }
        }
    }

    fn ends_at(&self, at: &BTreeMap<(Leg, usize), DotEntry>, lane: &Leg, row: usize) -> bool {
        at.get(&(lane.to_owned(), row))
            .is_some_and(|e| e.events.iter().any(|ev| matches!(*ev, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "temporary_drop")))
    }

    /// `if a && b? { .. }`: the `?`'s exit is marked on the lane of the `if`'s
    /// arm, not on lanes of its own. Whether each exit's mark of the fork
    /// (of its one arm, if given) is.
    fn exits_on_another_lane(&self, key: &BranchId, arm: Option<usize>) -> Vec<bool> {
        if !crate::text_oracle::v2::enabled() { return Vec::new(); }
        self.place.boundaries.iter()
            .filter(|b| b.structure == "fn_exit" && b.leg.0.last().is_some_and(|(k, i)| k == key && arm.is_none_or(|arm| arm == *i)))
            .map(|b| {
                let lane = self.lane_at(&b.leg, b.row);
                !lane.is_empty() && lane.0.iter().all(|(k, _)| k != key)
                    && self.plan.get(key).is_none_or(|b| b.lane.as_ref() != Some(&lane))
            }).collect()
    }

    fn exit_stub(&self, lane: &Leg) -> bool {
        self.place.plan.lanes.get(lane).and_then(|l| l.arm.as_ref())
            .is_some_and(|a| self.plan.get(&a.branch).is_some_and(|b| crate::facts::draw_model::cells::stub_fork(b.why)))
    }

    fn stroke_end_y(&self, anchors: &SiteLayout, lane: &Leg, row: usize, row_y: i64, start: bool, site: Option<SiteId>) -> i64 {
        let branch = dividing(self.plan, lane).into_iter().filter(|(_, b)| !crate::facts::draw_model::cells::stub_fork(b.why))
            .find(|(_, b)| if start { b.join == Some(row) } else { b.fork == Some(row) });
        match branch {
            Some((key, _)) => (if start { anchors.join.get(key) } else { anchors.fork.get(key) }).copied().unwrap_or(row_y),
            None => anchors.dots.get(&(lane.to_owned(), row)).copied()
                .or_else(|| anchors.site(site, lane).filter(|y| (y - row_y).abs() < LINE_SPACE / 2))
                .unwrap_or_else(|| anchors.on_lane(lane, row_y)),
        }
    }
}

/// Mutable per-column accumulators populated across the column-rendering stages.
struct ColState<'a> {
    cell_check: Option<contract::PendingCells>,
    at: BTreeMap<(Leg, usize), DotEntry>,
    slot_stores: BTreeMap<(Leg, usize), Vec<(String, LineMeta)>>,
    slot_hold_ids: BTreeMap<(Leg, usize), BTreeSet<usize>>,
    slot_conditions: BTreeMap<(Leg, usize), Option<String>>,
    slot_stored_refs: BTreeMap<(Leg, usize), Vec<crate::facts::draw_model::StoredReference>>,
    exit_drops: BTreeMap<(Leg, usize), Vec<crate::facts::ScopeEnd>>,
    members: BTreeMap<(Leg, usize), Vec<&'a ModelBoundary>>,
    neutral_marks: BTreeSet<(Leg, usize)>,
    prep_strokes: Vec<(Leg, usize, usize, String)>,
    staged_forks: Vec<(BranchId, Leg, usize, Option<String>, Vec<(Leg, bool)>)>,
    fork_slanted: BTreeSet<Leg>,
    trunk_runs: Vec<(usize, i64, usize, i64, State, std::ops::Range<usize>, crate::facts::draw_model::SpanSites)>,
    trunk_lines: Vec<(State, VerticalLineData, (usize, usize), (usize, usize), &'static str, (Option<SiteId>, Option<SiteId>))>,
    drawn_spans: BTreeMap<Leg, Vec<(usize, usize)>>,
    /// The lines already placed for this column's `break`s (`break_tracks`).
    break_tracks: Vec<((f64, f64), (f64, f64))>,
    arm_segments: BTreeMap<Leg, Vec<PendingArmSeg>>,
    entry_releases: BTreeMap<(Leg, usize), i64>,
    entry_slants: BTreeSet<Leg>,
    retired_joins: BTreeSet<BranchId>,
    exits_at: BTreeMap<Leg, usize>,
    prep_ends: Vec<(Leg, usize, usize)>,
}

impl<'a> ColState<'a> {
    fn new(cell_check: Option<contract::PendingCells>) -> Self {
        Self {
            cell_check,
            at: BTreeMap::new(),
            slot_stores: BTreeMap::new(),
            slot_hold_ids: BTreeMap::new(),
            slot_conditions: BTreeMap::new(),
            slot_stored_refs: BTreeMap::new(),
            exit_drops: BTreeMap::new(),
            members: BTreeMap::new(),
            neutral_marks: BTreeSet::new(),
            prep_strokes: Vec::new(),
            staged_forks: Vec::new(),
            fork_slanted: BTreeSet::new(),
            trunk_runs: Vec::new(),
            trunk_lines: Vec::new(),
            drawn_spans: BTreeMap::new(),
            break_tracks: Vec::new(),
            arm_segments: BTreeMap::new(),
            entry_releases: BTreeMap::new(),
            entry_slants: BTreeSet::new(),
            retired_joins: BTreeSet::new(),
            exits_at: BTreeMap::new(),
            prep_ends: Vec::new(),
        }
    }
}

/// Output of Stage 2a (`evaluate_boundary_dot`) consumed by Stage 2b
/// (`qualify_and_record_boundary_dot`) for one drawn boundary.
struct BoundaryDotOutcome<'a> {
    events: Vec<&'static str>,
    lines: Vec<String>,
    draw_drop: bool,
    keys: Vec<Option<LineKey>>,
    metas: Vec<LineMeta>,
    stated_effects: Vec<EffectId>,
    identity_ends: Vec<(rustc_middle::mir::Local, crate::facts::ScopeEnd)>,
    stated_ends: Vec<crate::facts::ScopeEnd>,
    before: Option<Permission>,
    lane: Leg,
    _marker: std::marker::PhantomData<&'a ()>,
}

/// Output of Stage 2g (`prepare_lane_spans`) passed to Stage 2h (`emit_lane_span_segments`).
struct PreparedLaneSpans {
    x: f64,
    fork: Option<usize>,
    join: Option<usize>,
    marks: BTreeSet<usize>,
    first: usize,
    last: usize,
    parent_x: f64,
    label: Option<String>,
    seams: BTreeSet<usize>,
    spans: Vec<crate::facts::draw_model::LaneSpan>,
}

/// Renders one non-function column timeline (`hash`, `timeline`) through all
/// column stages (boundary evaluation, notes, site anchors, spans, geometry,
/// flushing, and pending-dot emission).
fn render_timeline_column(rs: &mut RenderState<'_>, hash: u64, timeline: &crate::svg_generator::data::Timeline) {
    let rap = &timeline.resource_access_point;
    if rap.is_fn() { return; }
    let (Some(data), Some(&fn_row), Some(start)) = (rs.layout.get(&hash), rs.vd.fn_start_lines.get(&hash), rs.vd.fn_source_lines.get(&hash)) else { return };
    let fn_line = rs.source_line(fn_row);
    let debug = std::env::var_os("RV3_SINGLE_DEBUG").is_some();
    let Some(body) = rs.bodies.iter().find(|b| b.function.body == start.body) else {
        if debug { eprintln!("RV3_SINGLE_DEBUG no body for {} at fn line {fn_line}; bodies {:?}", rap.name(), rs.bodies.iter().map(|b| b.fn_line).collect::<Vec<_>>()); }
        return;
    };
    let bound = body.model.column_place(rs.vd.column_places.get(&hash).map_or(&[], Vec::as_slice), rs.vd.synthetic_places.get(&hash));
    if std::env::var_os("RV3_PLAN_CENSUS").is_some() {
        let cause = match (rs.vd.synthetic_places.get(&hash), rs.vd.column_places.get(&hash)) {
            (Some(_), _) => "a temporary the model doesn't track",
            (None, Some(_)) => "locals the facts give no column of this name",
            (None, None) => "no compiler local (a parameter or temporary label, a static the facts don't name)",
        };
        match bound {
            Some((place, binding)) => {
                eprintln!("RV3_PLAN\tbinding\t{binding:?}\t{}", rap.name());
                for (class, why, at) in crate::facts::draw_model::plan_gaps(place) { eprintln!("RV3_PLAN\t{class}\t{why}\t{}\t{at}", rap.name()); }
                for (key, b) in &place.plan.branches { eprintln!("RV3_PLAN\tfork\t{}\t{}\t{key}\t{:?}-{:?}", b.why, rap.name(), b.fork, b.join); }
            }
            None => eprintln!("RV3_PLAN\tidentity\t{cause}\t{}", rap.name()),
        }
    }
    let Some((place, _)) = bound else {
        if debug { eprintln!("RV3_SINGLE_DEBUG no place {} in fn line {fn_line}; places {:?}", rap.name(), body.model.places.values().map(|p| &p.name).collect::<Vec<_>>()); }
        return;
    };
    if std::env::var("RV3_SINGLE_DUMP").is_ok_and(|n| n == "*" || n == *rap.name()) {
        eprintln!("RV3_SINGLE_DUMP {} fn {fn_line} branches {:?} loops {:?} JSON {}", rap.name(), body.branches, body.loop_heads,
            serde_json::to_string(place).unwrap_or_else(|e| format!("unserializable: {e}")));
    }
    if !rs.plan_only && body.claims.is_some() {
        if let [p] = body.model.sites.places[place.place_ix.0 as usize].typed.as_slice() {
            if p.projection.is_empty() {
                rs.rctx.header_bindings.insert(hash, text_claims::Binding::Declaration.token(body, p.local, rap.name()));
            }
        }
    }
    let mut cell_check: Option<contract::PendingCells> = None;
    if rs.rctx.contract.enabled() {
        use crate::facts::draw_model::cells;
        let drop_rows: BTreeSet<usize> = place.boundaries.iter().filter(|b| b.effects.contains(&Fx::Drop)
            && (b.drops.is_empty() || b.drops.iter().any(|d| d.how != DropHow::NothingToDrop))).map(|b| b.row).collect();
        let cx = cells::CheckContext { temporary: rs.vd.synthetic_places.contains_key(&hash), loop_rows: body.model.loop_rows.clone(), drop_rows,
            end_row: body.model.last_line, undrawn: Vec::new() };
        cell_check = Some(contract::PendingCells { hash,
            function: body.model.function.clone(), place: rap.name().clone(), cells: place.cells.clone(),
            branches: place.plan.branches.clone(), cx });
    }
    let typed = typed_rap(rap, &rs.vd.state_table, body, Some(place));
    let rap = &typed;
    let x0 = data.x_val as f64;
    let plan = &place.plan.branches;
    let forked: BTreeSet<&BranchId> = plan.iter().filter(|(_, b)| b.divides()).map(|(key, _)| key).collect();
    let edge_stub_ends: BTreeSet<(Leg, usize)> = plan.iter().filter(|(_, pb)| pb.why == crate::facts::draw_model::cells::EDGE_FORK)
        .flat_map(|(key, pb)| pb.arms.iter().filter(|a| a.exit_stub).map(move |a| (key, pb, a)))
        .filter_map(|(key, pb, a)| { let lane = arm_lane(pb.lane.as_ref()?, key, a.index);
            Some((pb.lane.clone()?, place.plan.lanes.get(&lane)?.spans.iter().map(|sp| sp.to).max()?)) }).collect();
    let mut anchors = SiteLayout::new(plan, x0, &|row| rs.y_of(row).map(|(_, y)| y));
    let guard_exit = guard_exit::place(body, place, &mut anchors, &rs.col_lanes);
    if guard_exit.is_none() && crate::text_oracle::v2::enabled() {
        departures::separate(place, &mut anchors, &rs.col_lanes);
    }
    rs.col_lanes.entry(hash).or_default().extend(anchors.x.values().map(|x| *x as i64));
    rs.arrow_lanes.entry(hash).or_default().extend(anchors.x.iter().filter(|(lane, _)| !place.plan.lanes.get(*lane)
        .and_then(|l| l.arm.as_ref()).is_some_and(|a| plan.get(&a.branch).is_some_and(|b| crate::facts::draw_model::cells::stub_fork(b.why))))
        .map(|(_, x)| *x as i64));
    let parts = part_transfer_boundaries(body, place,
        &|p: &PlaceId| rs.body_cols.column_for_place(body.function.body, p).is_some());
    let cc = ColCtx {
        guard_exit,
        hash, data, body, place, rap, plan, forked, edge_stub_ends,
        recording: rs.rctx.contract.enabled(),
        body_ix: body.function.body.index.as_u32(),
        census: site_census(),
    };
    let mut cs = ColState::new(cell_check);
    let exit_conditions = {
        let ctx = Ctx {
            body, table: &rs.vd.state_table, rap, place, source_to_panel: &rs.source_to_panel,
            stated_ends: Default::default(), exit_conditions: Default::default(),
            stated_effects: Default::default(), identity_ends: Default::default(),
            cols: &rs.body_cols, stated_cleanup: &rs.stated_cleanup,
            stated_staged: &rs.stated_staged, part: Default::default(),
        };
        let unused=unused_parameter(&cc);
        for (b, part) in place.boundaries.iter().filter(|b| b.after_join.is_none()).map(|b| (b, None))
            .chain(parts.iter().map(|(b, p)| (b, Some(p))))
            .chain(place.boundaries.iter().filter(|b| b.after_join.is_some()).map(|b| (b, None)))
        {
            if part.is_none() && unused.is_some_and(|(row,_,_)| b.row==row
                && b.attachment==Some(crate::facts::draw_model::Attachment::LivenessEnd)) {continue}
            if let Some(outcome) = evaluate_boundary_dot(&cc, rs.vd, &ctx, &mut cs.exit_drops, b, part) {
                qualify_and_record_boundary_dot(&cc, rs.vd, &anchors, &ctx, &mut cs, b, part, outcome);
            }
        }
        attach_column_returns_and_release_notes(&cc, rs.vd, &ctx, &mut cs);
        attach_column_writes_and_owner_notes(&cc, rs.vd, &rs.body_cols, &rs.layout_cols, &ctx, &mut cs);
        attach_column_constructions_forks_and_folds(&cc, rs.vd, &ctx, &mut cs, &mut rs.exit_folds);
        let ec = std::mem::take(&mut *ctx.exit_conditions.borrow_mut());
        ec
    };
    register_column_site_anchors(&cc, &cs, &mut anchors, &mut rs.phase_maps, &mut rs.site_dots, &rs.display);
    let anchors = &anchors;
    for (lane, lane_plan) in &place.plan.lanes {
        if let Some(prep) = prepare_lane_spans(&cc, rs.vd, &rs.body_cols, &mut cs, anchors, lane, lane_plan) {
            emit_lane_span_segments(&cc, rs, &mut cs, anchors, lane, lane_plan, prep);
        }
    }
    break_routes::connect(&cc, rs, &mut cs, anchors);
    fork_paths::split(&cc, rs, &mut cs, anchors);
    draw_column_entry_and_exit_slants(&cc, rs, &mut cs, anchors);
    draw_column_fork_and_join_geometry(&cc, rs, &mut cs, anchors);
    flush_column_lines_and_runs(&cc, rs, &mut cs, anchors);
    fold_floating_dots_and_emit_pending_dots(&cc, rs, cs, anchors, &exit_conditions, &parts);
    fork_paths::cleanup(&cc, rs);
}

/// Stage 2a: filters a single boundary of a column, computes its pre-boundary
/// permission and exit wording, and invokes `ctx.dot(...)`, returning the raw
/// dot clauses and identity metadata if the boundary produces any clauses.
fn evaluate_boundary_dot<'a>(
    cc: &ColCtx<'a>,
    vd: &VisualizationData,
    ctx: &Ctx<'_>,
    exit_drops: &mut BTreeMap<(Leg, usize), Vec<crate::facts::ScopeEnd>>,
    b: &ModelBoundary,
    part: Option<&(String, PlacePhrase)>,
) -> Option<BoundaryDotOutcome<'a>> {
    let body = cc.body;
    let place = cc.place;
    let rap = cc.rap;
    let plan = cc.plan;
    let body_ix = cc.body_ix;
    let census = cc.census;
    *ctx.part.borrow_mut() = part.cloned();
    // (RV3_SITE_CENSUS: an effect kind the boundary states with no
    // occurrence of it, before the dot map reads the boundary.)
    if census {
        let mut id = MarkIdentity::default();
        id.boundary(&body.model, b);
        let roles: BTreeSet<Fx> = id.effects.iter().map(|t| t.role).collect();
        for kind in &b.effects {
            let name = format!("{kind:?}");
            if !roles.contains(kind) {
                eprintln!("RV3_KIND_WITHOUT_ORIGIN\t{}\t{}\t{}\t{}\t{name}\t{}\t{}", body.model.function, rap.name(), b.row, b.leg, b.structure, sites_token(body_ix, &b.sites));
            }
        }
    }
    if !b.selection.is_dot() && !matches!(b.structure, "fork" | "join" | "fn_entry" | "fn_entry_field" | "fn_exit" | "cleanup" | "loop_end" | "loop_exit" | "never_returns" | "break_jump") {
        cc.skipped(b, "selection");
        return None;
    }
    // (geoR: `painted`, the model's notion of a drawn mark: a storage
    // boundary with nothing to state draws no dot. Forks and joins
    // are placed below.)
    if !matches!(b.structure, "fork" | "join") && !crate::facts::draw_model::painted(b, plan) { cc.skipped(b, "silent"); return None; }
    // A join no arm reaches, that leaves the place no value: every
    // arm's lane ended inside the branch (moved in each arm), and no
    // arm's edge into the join holds a value (nor is an arm with no
    // rows of its own drawn inactive up to it); nothing meets there.
    if b.structure == "join" && !b.changed && b.branch.as_ref().and_then(|key| Some((key, plan.get(key)?))).is_some_and(|(key, pb)|
        !pb.join_cell.as_ref().is_some_and(Permission::has_value) && pb.join.is_some_and(|j| pb.arms.iter().all(|a| {
            let lane = arm_lane(pb.lane.as_ref().unwrap_or(&Leg::default()), key, a.index);
            // (geoR: where the place has no value at the join and was
            // never moved there, no cell or an unassigned one, an arm
            // that leaves the branch, a `return`, a `break`, brings
            // nothing to it, nor one whose own path ends the place
            // inside the branch, at a drop or scope end on its leg.)
            let nothing_there = pb.join_cell.as_ref().is_none_or(|c| c.init == crate::facts::table::Init::Unassigned);
            let ends_in_arm = place.boundaries.iter().any(|o| o.leg == lane && pb.fork.is_some_and(|f| o.row >= f) && o.row <= j
                && o.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::TempDrop | Fx::StorageDead | Fx::ScopeEnd)));
            nothing_there && (a.leaves_branch() || a.exit.as_ref().is_none_or(|e| !e.has_value()) && ends_in_arm) ||
            // (An arm with no cell at its exit: the place's storage
            // ended inside it, so it brings nothing either.)
            // (An arm whose exit cell has no value brings none, though
            // its lane reaches the join's row: its line ends at a drop
            // on that row, before the paths meet.)
            // (Both only where the place has no cell at the join at
            // all: a join cell that holds no value is a state the
            // join's mark states.)
            (a.exit.as_ref().is_some_and(|e| !e.has_value()) || a.exit.is_none() && pb.join_cell.is_none())
                && (a.exit.is_some() && pb.join_cell.is_none() && place.boundaries.iter().any(|o| o.row == j && o.leg == lane
                        && o.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::TempDrop | Fx::StorageDead | Fx::ScopeEnd)))
                    || (a.rows.is_some() || !pb.fork_cell.as_ref().is_some_and(Permission::has_value))
                        && !place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.to >= j)))
        }))) { cc.skipped(b, "join_nothing_meets"); return None; }
    // The model can name one path with its arms in either order
    // ("65.0/58.1", "58.1/65.0"): read the boundary's path from both.
    let canon = |l: &Leg| { let mut c = l.0.clone(); c.sort_unstable(); c };
    let path: Vec<&Interval<Permission>> = place.legs.iter().filter(|(l, _)| canon(l) == canon(&b.leg)).flat_map(|(_, ivs)| ivs).collect();
    let starts = path.iter().any(|iv| iv.from == b.row && has_value(&iv.state));
    // (The model's cover first: the boundary's path's span reaching
    // the row from above, `PlacePlan::cover`; the path's intervals
    // only where the cover cuts the row, an arm's region.)
    let covered = place.plan.cover.iter().filter(|c| canon(&c.leg) == canon(&b.leg) && c.from < b.row && b.row <= c.to)
        .max_by_key(|c| c.from).map(|c| &c.state);
    // (lfN, R8: not an interval the place's storage ended after, a
    // `StorageDead` between it and the row: the column's earlier
    // variable of the same name, `let s = 5;` in a block before
    // this `let s = 6;`. The new variable starts with no value.)
    // (lfS: also an interval of an enclosing leg, whose storage end
    // is on that leg: the column's earlier `let p` in a block
    // before an `if` whose arm holds this `let p`.)
    let storage_ended = |legs: &[&Leg], from: usize| place.boundaries.iter().any(|o| {
        let before_b = match (body.model.boundary_pos(o), body.model.boundary_pos(b)) {
            (Some(op), Some(bp)) => o.row != b.row && body.model.exec_order.strictly_acyclic_reaches(op, bp),
            _ => o.row < b.row,
        };
        legs.contains(&&o.leg) && o.row >= from && before_b && o.effects.contains(&Fx::StorageDead)
    });
    let ended = |iv: &&Interval<Permission>| iv.to < b.row && storage_ended(&[&b.leg], iv.to);
    // Before the row: on the boundary's path, else (an arm that
    // starts on this row) on the legs it branches from.
    let enclosing: Vec<&Interval<Permission>> = place.legs.iter()
        .filter(|(l, _)| { let c = canon(l); c.len() < canon(&b.leg).len() && c.iter().all(|x| canon(&b.leg).contains(x)) })
        .flat_map(|(l, ivs)| ivs.iter().filter(move |iv| !(iv.to < b.row && storage_ended(&[&b.leg, l], iv.to))))
        .collect();
    let before = covered.or_else(|| path.iter().filter(|iv| iv.from < b.row && !ended(iv)).max_by_key(|iv| iv.from)
        .or_else(|| enclosing.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| (iv.from, iv.to)))
        // A place given its value on an earlier row and first
        // observed on this one (a parameter's last use on the row
        // after its signature): it enters the row in the row's
        // first observed state, before the row's effects. (Only on
        // a leg drawn as itself: an undivided arm's point is one
        // path's, not the drawn line's.)
        .or_else(|| (cc.lane_at(&b.leg, b.row) == b.leg && place.boundaries.iter().any(|o| {
                let before_b = match (body.model.boundary_pos(o), body.model.boundary_pos(b)) {
                    (Some(op), Some(bp)) => o.row != b.row && body.model.exec_order.strictly_acyclic_reaches(op, bp),
                    _ => o.row < b.row,
                };
                before_b && o.effects.contains(&Fx::Init)
                    && canon(&o.leg).iter().all(|x| canon(&b.leg).contains(x))
                    // (lfN: whose storage hasn't ended since, as above.)
                    && !place.boundaries.iter().any(|sd| (sd.leg == b.leg || sd.leg == o.leg)
                        && match (body.model.boundary_pos(o), body.model.boundary_pos(sd), body.model.boundary_pos(b)) {
                            (Some(op), Some(sp), Some(bp)) => sd.row != b.row
                                && body.model.exec_order.acyclic_reaches(op, sp)
                                && body.model.exec_order.strictly_acyclic_reaches(sp, bp),
                            _ => sd.row >= o.row && sd.row < b.row,
                        }
                        && sd.effects.contains(&Fx::StorageDead))
            })
            ).then(|| path.iter().find(|iv| iv.from == b.row)).flatten())
        .map(|iv| &iv.state));
    // The place keeps a value on this leg past the row (a point
    // observed after it), not just at the row itself.
    // (A scope end or drop no stroke of its lane arrives at, after
    // the path ran on a deeper leg the boundary's leg doesn't name
    // (an arm the place isn't divided at): the place's state before
    // it is the table's cell right before the boundary's statement,
    // when that holds no value. Not at a reassignment.)
    let lane = mark_lane(plan, b);
    let arrives = place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.from < b.row && sp.to >= b.row));
    let reassigns = place.boundaries.iter().any(|o| o.row == b.row && o.effects.contains(&Fx::Init));
    let exact_before = (!arrives && !reassigns && b.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead)))
        .then(|| b.at.or_else(|| b.point.map(|p| match p {
            crate::facts::schema::SegmentPoint::Before(at) | crate::facts::schema::SegmentPoint::After(at) => at,
            crate::facts::schema::SegmentPoint::Edge { from, .. } => from,
        }))).flatten()
        .and_then(|at| vd.state_table.row_plan_cell(body.function, ctx.column_key(), crate::facts::schema::SegmentPoint::Before(at)))
        .map(|o| permission_of(o.cell));
    let before = match &exact_before { Some(p) if !p.has_value() => Some(p), _ => before };
    let continues = path.iter().any(|iv| has_value(&iv.state) && iv.to > b.row);
    // geo7core: an exit mark's wording and event come from the cell
    // table (`cells::exit_wording`), not from whether its drawn lane
    // goes on. A boundary on an exit's path whose place goes on on
    // another path of its division group (an arm the place isn't
    // divided at that leaves, a `break` or a `return`, or a loop's
    // returning arm the model counts as the leg it leaves going on,
    // `return i;` inside a `for`): the arm's scope end is the leaving
    // path's (`leaves_undivided`); an end on a row past which the
    // place goes on is one path's (`exit_continues`).
    let written_exit = place.boundaries.iter().any(|o| o.leg == b.leg && o.row == b.row && o.structure == "fn_exit"
        && o.route.as_ref().is_some_and(|r| r.kind.is_some()));
    let path_end = place.boundaries.iter().find(|o| o.leg == b.leg && o.row == b.row && o.structure == "fn_exit");
    let exit_id = path_end.and_then(|o| o.route.as_ref()).and_then(|r| r.written).and_then(|w| place.cells.exit_written(w))
        .or_else(|| path_end.and_then(|_| place.cells.exits.iter()
            .find(|(_, e)| e.kind == crate::facts::draw_model::ExitKind::Diverge && e.row == b.row).map(|(id, _)| *id)));
    let wording = crate::facts::draw_model::cells::exit_wording(&place.cells, plan, &crate::facts::draw_model::cells::ExitMark {
        leg: &b.leg, row: b.row, after_join: b.after_join.as_ref(), path_ends: path_end.is_some(), written_exit,
        own_continues: continues, exit: exit_id });
    // (geo10: on an arm the place's line divides at only because a
    // `break` there leaves the loop it is declared in (geo9b,
    // `PlaceModel::left_arms`), a mark where that `break` ends its path is
    // still said with the exit's condition, as it was while the arm was
    // drawn undivided: "If the loop ends through the `break` at L13, …".)
    // (Its leg's samples past the row are that `break`'s own cleanup, at
    // the loop body's closing brace, and the rows after the loop.)
    let left_arm_exit = written_exit && path_end.is_some()
        && b.leg.0.last().is_some_and(|arm| place.left_arms.contains(arm));
    let (leaves_undivided, exit_continues) = (wording.leaves_undivided || left_arm_exit, wording.continues);
    let lane = mark_lane(plan, b);
    // A new value's arrival on the row (the wording of the value a
    // reassignment gives; whether a drop is the reassignment's is
    // `Drop.at_reassign`'s, in `dot`): a value before the row and a
    // store on it, or one the place keeps past the row on this path
    // (`v = (v.1, v.0)`; the plan's cover: a leg the place's own fork
    // divides doesn't own the arms' rows).
    let reassigned = before.is_some_and(has_value) && place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Init))
        || place.plan.cover.iter().filter(|c| { let (l, own) = (canon(&c.leg), canon(&b.leg));
                l.iter().all(|x| own.contains(x)) || own.iter().all(|x| l.contains(x)) })
            .any(|c| c.from <= b.row && c.to > b.row && has_value(&c.state));
    // Whether the drawn lane goes on past the row: a path the model
    // draws on this lane (`lane_of`) observes a value past the row.
    // (Not the lane's carried fills: a `for` pass's rows past a
    // `break` hold no observation.) Only a reference's liveness end
    // reads it, about its drawn line; exit marks read the cell table
    // (`exit_continues`, geo7core).
    let continues_on_drawing = place.legs.iter().any(|(leg, ivs)| ivs.iter().any(|iv|
        iv.to > b.row && has_value(&iv.state) && cc.lane_at(leg, iv.from) == lane));
    if b.effects.contains(&Fx::Drop) && before.is_some_and(|p| p.init == crate::facts::table::Init::Own && !p.partial) {
        for end in place.locals.iter().flat_map(|&local| body.scope_ends.for_place(local, rap.name())) {
            if end.row == b.row && end.effect.runs() && runs_exit_end(body, place, b, end) {
                exit_drops.entry((lane.clone(), b.row)).or_default().push(end.clone());
            }
        }
    }
    // agg5 (1682): a place with nothing to drop whose arm's path
    // ends at a `-> !` call that doesn't start a panic (`quit()`),
    // its line ending there: no scope ends at the call, so its mark
    // is the call's never-returns mark, as for the places rgap2's
    // `never_departures` gives the call, never "c goes out of scope".
    let never_patched = (!exit_continues).then(|| quiet_never_return(body, rap, b)).flatten()
        .map(|(at, call)| ModelBoundary { call: Some(call), never_returns: Some((at, false)), ..b.clone() });
    let dot_b = never_patched.as_ref().unwrap_or(b);
    ctx.stated_effects.borrow_mut().clear();
    ctx.identity_ends.borrow_mut().clear();
    ctx.stated_ends.borrow_mut().clear();
    let (mut events, mut lines, draw_drop, mut keys, mut metas) = ctx.dot(dot_b, starts, before, continues, continues_on_drawing, exit_continues,
        reassigned, leaves_undivided);
    // `if a && b? { .. }`: the `?` has no lane of its own there. Its exit
    // is one path's, and must not end the arm's lane it is drawn on.
    if crate::text_oracle::v2::enabled() && written_exit && continues_on_drawing
        && !lane.is_empty() && lane.0.len() < b.leg.0.len() && b.leg.0.starts_with(&lane.0)
    {
        for e in events.iter_mut() {
            *e = match *e {
                "owner_go_out_of_scope" => if draw_drop { "exit_path_drop" } else { "exit_path_scope_end" },
                "ref_go_out_of_scope" => "exit_path_scope_end",
                other => other,
            };
        }
    }
    // (D82.3: a mark where a test's false path goes on says why,
    // keyed as the mark's last clause.)
    if b.structure != "guard_fail" {
        for line in ctx.cond_why_lines(b) {
            if lines.contains(&line) { continue; }
            keys.resize(lines.len(), None);
            keys.push(keys.last().copied().flatten());
            metas.resize(lines.len(), LineMeta::default());
            metas.push(LineMeta::default());
            lines.push(line);
        }
    }
    let stated_effects = std::mem::take(&mut *ctx.stated_effects.borrow_mut());
    let identity_ends = std::mem::take(&mut *ctx.identity_ends.borrow_mut());
    let stated_ends = std::mem::take(&mut *ctx.stated_ends.borrow_mut());
    if events.is_empty() { cc.skipped(b, "no_clause"); return None; }
    Some(BoundaryDotOutcome {
        events,
        lines,
        draw_drop,
        keys,
        metas,
        stated_effects,
        identity_ends,
        stated_ends,
        before: before.cloned(),
        lane,
        _marker: std::marker::PhantomData,
    })
}

/// Stage 2b: qualifies a boundary's lines (reference/slot stores, exit drops,
/// shared-path qualifiers, fork/join mark selection) and merges them into `cs.at`.
#[allow(clippy::too_many_arguments)]
fn qualify_and_record_boundary_dot<'a>(
    cc: &ColCtx<'a>,
    vd: &VisualizationData,
    anchors: &SiteLayout,
    ctx: &Ctx<'_>,
    cs: &mut ColState<'a>,
    b: &'a ModelBoundary,
    part: Option<&(String, PlacePhrase)>,
    outcome: BoundaryDotOutcome<'a>,
) {
    let body = cc.body;
    let place = cc.place;
    let rap = cc.rap;
    let plan = cc.plan;
    let forked = &cc.forked;
    let edge_stub_ends = &cc.edge_stub_ends;
    let recording = cc.recording;
    let BoundaryDotOutcome {
        events, mut lines, draw_drop, keys, mut metas,
        stated_effects, identity_ends, stated_ends, before, lane, ..
    } = outcome;
    let before = before.as_ref();
    let _ = (ctx, part);
    let at = &mut cs.at;
    let slot_stores = &mut cs.slot_stores;
    let slot_hold_ids = &mut cs.slot_hold_ids;
    let slot_stored_refs = &mut cs.slot_stored_refs;
    let members = &mut cs.members;
    let mut slot_store: Vec<(String, LineMeta)> = Vec::new();
    let mut hold_ids: BTreeSet<usize> = BTreeSet::new();
    let mut stored_refs: Vec<crate::facts::draw_model::StoredReference> = Vec::new();
    if rap.is_ref() && events.contains(&"acquire") {
        if let Some(targets) = reference_contents_at(place, &b.leg, b.row).flatten() {
            // The value can have come from an earlier iteration. Copying
            // the saved reference doesn't reborrow through today's element.
            let lenders = if events.contains(&"copy")
                && targets.iter().any(|t| t.element && t.reborrow.is_some())
            {
                let mut origins = targets.clone();
                for t in &mut origins {
                    if t.element {
                        t.reborrow = None;
                    }
                }
                titles::reference_target_labels(&origins)
            } else {
                titles::reference_target_labels(targets)
            };
            let another = before.is_some_and(has_value);
            if b.parent_store && lines.is_empty() {
                slot_store.push((format!("{} is given {} reference", styled_name_html(rap.name()), if another { "another" } else { "a" }), LineMeta::default()));
            }
            let exposed = b.at.is_some_and(|at| place.locals.iter().any(|&l|
                body.flow.references.exposed(&body.model, l, at) && !body.flow.references.exact_writes.contains(&l)));
            let title = if exposed { uncertain_lender(rap, &lenders) } else { titles::reference_lender_title(rap, &lenders) };
            let meta = if lenders.len() == 1 && !exposed {
                let target_html = lenders.first().unwrap().clone();
                let initially_plain = match targets.as_slice() {
                    [t] if t.caller && !t.element && !t.within && t.reborrow.is_none() => Some(t.place.name.clone()),
                    _ => None,
                };
                LineMeta::kind(StmtKind::RefState {
                    holder: rap.name().clone(), mutable: rap.is_mutref(), target_plain: strip_html_spans(&target_html),
                    target_html, initially_plain, is_caller: targets.iter().all(|t| t.caller),
                })
            } else { LineMeta::default() };
            let candidates = b.at.is_some_and(|store| body.flow.references.uncertain_stores.contains_key(&store));
            let title = if candidates && b.at.is_some_and(|store| body.flow.references.uncertain_stores.get(&store)
                .is_some_and(|p| body.flow.references.exposed(&body.model, p.local, store))) {
                format!("Both arguments are possible sources for {}. A write through an alias may have changed the input reference", styled_name_html(rap.name()))
            } else if candidates && lenders.len() == 2 {
                format!("The borrow checker considers {} possible sources for {}", lenders.iter().cloned().collect::<Vec<_>>().join(" and "), styled_name_html(rap.name()))
            } else { title };
            let mut meta=meta;
            if !exposed && lenders.len()==1 {
                if let Some(local)=ctx.column_key().local() {
                    for &k in &b.loans {
                        if let Some(at) = vd
                            .state_table
                            .loan(body.function, k)
                            .and_then(|i| i.issue)
                            .filter(|at| Some(*at) == b.at)
                        {
                            meta.tokens.push(text_claims::Point::Issue(k).token(
                                body,
                                local,
                                rap.name(),
                                at,
                            ));
                        }
                    }
                }
            }
            slot_store.push((title, meta));
        }
        let reference_store = body.writes.iter().any(|(w, _)|
            Some(w.site.at) == b.at && w.column == *rap.name() && place.locals.contains(&w.local));
        if !reference_store {
        if let Some(cell) = ctx.cell_after_at(&b.leg, b.row).and_then(|c| c.cell.ok()) {
            let mut ids: BTreeSet<_> = cell.holds.iter().copied().collect();
            // (Alternatives that each store the reference on this row,
            // an or-pattern's: the cell after is one of them; each
            // keeps its own loan, G5, where the one sampled still
            // holds its loan after the row.)
            if !ids.is_empty() && place.alternative_stores.contains(&(b.leg.clone(), b.row)) {
                ids.extend(place.boundaries.iter().filter(|o| o.leg == b.leg && o.row == b.row && o.at.is_some()
                        && (o.effects.contains(&Fx::Init) || o.effects.contains(&Fx::Repoint)))
                    .flat_map(|o| o.loans.iter().copied().filter(|&l| vd.state_table.loan(body.function, l)
                        .is_some_and(|i| i.issue == o.at && i.lender_local.is_none_or(|lender| !place.locals.contains(&lender))))));
            }
            hold_ids.extend(ids);
        }
        }
    }
    if !rap.is_ref() && events.contains(&"acquire") {
        let carried_from = place.carried.get(&b.leg).and_then(|c| c.iter().find(|c| c.row == b.row)).map(|c| c.from);
        if let Some(targets) = place.iterator_contents.get(&(b.leg.clone(), b.row))
            .or_else(|| carried_from.and_then(|from| place.iterator_contents.get(&(b.leg.clone(), from)))) {
            let targets = titles::reference_target_labels(targets);
            let contents = format!("{} is an iterator over {}", styled_name_html(&place.name),
                targets.into_iter().collect::<Vec<_>>().join(" or "));
            for line in &mut lines { *line = line.replace(titles::REFERENCES_UNKNOWN, ""); }
            for (line, _) in &mut slot_store { *line = line.replace(titles::REFERENCES_UNKNOWN, ""); }
            slot_store.push((contents, LineMeta::default()));
        }
        if let Some(stored) = place.carried_contents.get(&(b.leg.clone(), b.row))
            .or_else(|| carried_from.and_then(|from| place.carried_contents.get(&(b.leg.clone(), from)))) {
            for line in &mut lines { *line = line.replace(titles::REFERENCES_UNKNOWN, ""); }
            for (line, _) in &mut slot_store { *line = line.replace(titles::REFERENCES_UNKNOWN, ""); }
            stored_refs.extend(stored.iter().cloned());
        }
    }
    // A cleanup sample can share the normal scope's brace even
    // though it runs only for an earlier MIR exit. Keep both true
    // destructor outcomes, with their occurrence conditions.
    let exit_positions: BTreeSet<_> = b.drops.iter().filter_map(|d|
        body.drops.exit_position_of(d.occurrence)).collect();
    // (lv2 item 3: not a sole `return`'s, the function's only way out:
    // its exit path is every path.)
    let sole_exit = body.vacuous_exit(Exit::Return) && exit_positions.iter().all(|(row, _)| body.exits.get(row).is_some_and(|e| e.as_slice() == [Exit::Return]));
    if !exit_positions.is_empty() && b.drops.iter().all(|d| d.occurrence.exit.is_some()) && !sole_exit {
        let sites = exit_positions.iter().map(|(row, col)| format!("L{}:C{col}", crate::row_space::shown_line(row))).collect::<Vec<_>>().join(" or ");
        let q = PathQualifier::branch_on(format!("On the exit path from {sites}"), format!("On the exit path from {sites}"), false);
        metas.resize(lines.len(), LineMeta::default());
        for (line, meta) in lines.iter_mut().zip(&mut metas) {
            if meta.qualifiers.is_empty() { meta.qualifiers.push(q.clone()); }
            else { let base = rendered_line(line, meta); meta.flatten_into(line, format!("On the exit path from {sites}: {base}")); }
        }
    } else if !b.drops.is_empty() && b.drops.iter().all(|d| d.occurrence.exit.is_none())
        && place.boundaries.iter().any(|other| other.row == b.row && cc.text_lane_at(&other.leg, other.row) == b.after_join.clone().unwrap_or_else(|| cc.text_lane_at(&b.leg, b.row))
            && other.drops.iter().any(|d| d.occurrence.exit.is_some())) {
        metas.resize(lines.len(), LineMeta::default());
        for (line, meta) in lines.iter_mut().zip(&mut metas) {
            let base = rendered_line(line, meta);
            meta.flatten_into(line, format!("On normal completion of this scope: {base}"));
            meta.normal_scope_wrapped = true;
        }
    }
    // Distinct MIR arms may occupy one dot. Qualify each occurrence
    // before composition, so a return and a non-return never become
    // two unconditional claims about the same execution.
    // (Or the row is one a sibling arm's code is written on too, `if
    // c { a } else { b }` on one line: G3.)
    // (vfix14a2, NC6: or the arm's own pattern test acts on the place on
    // its row, `[x2] =>`'s length test, which runs on the later arms'
    // paths too: `BodyModel::arm_tests`.)
    let arm_test = |other: &crate::facts::draw_model::ModelBoundary, a: &crate::facts::draw_model::ArmId|
        other.at.is_some_and(|at| body.model.arm_tests.get(&at) == Some(&a.branch));
    let shared_path = !b.arms.is_empty() && (place.boundaries.iter().any(|other|
        other.row == b.row && cc.text_lane_at(&other.leg, other.row) == b.after_join.clone().unwrap_or_else(|| cc.text_lane_at(&b.leg, b.row))
            && b.arms.iter().any(|a| other.arms.iter().any(|o| a.branch == o.branch && a.index != o.index) || arm_test(other, a)))
        // A skipped body has no sibling code. The fork itself is
        // shared with the skip edge even when only one arm acts here.
        // MIR separates dropping the old value and storing its
        // replacement. Both sides of that overwrite need the same
        // qualifier when they share the arm's dot.
        || (events.contains(&"move") && b.effects.contains(&Fx::Move)
                || b.drops.iter().any(|d| d.at_reassign)
                || (b.effects.contains(&Fx::Init) || events.contains(&"acquire")) && place.boundaries.iter().any(|o|
                    o.leg == b.leg && o.row == b.row && o.drops.iter().any(|d| d.at_reassign)))
            && b.arms.iter().any(|a| a.index == 0 && !forked.contains(&a.branch) && body.branches.get(&a.branch).is_some_and(|(fork, _)| *fork == Some(b.row))
            && body.arm_labels.get(&a.branch).and_then(|v| v.get(1)).is_some_and(|l| crate::svg_generator::data::no_else_case(l).is_some()))
        || b.arms.iter().any(|a| plan.get(&a.branch).is_some_and(|pb| {
            let on = |rows: Option<(usize, usize)>| rows.is_some_and(|(lo, hi)| lo <= b.row && b.row <= hi);
            let sibling_code = |rows: Option<(usize, usize)>| rows.is_some_and(|(lo, hi)| lo == b.row && hi == b.row || lo < b.row && b.row < hi);
            pb.arms.iter().any(|x| x.index == a.index && on(x.rows)) && pb.arms.iter().any(|x| x.index != a.index && sibling_code(x.rows))
        })))
        || (b.merge || b.structure == "join") && !b.leg.0.is_empty() && place.boundaries.iter().any(|other|
            other.row == b.row
                && cc.text_lane_at(&other.leg, other.row) == b.after_join.clone().unwrap_or_else(|| cc.text_lane_at(&b.leg, b.row))
                && (other.merge || other.structure == "join")
                && other.leg != b.leg);
    if shared_path && (b.merge || b.structure == "join" || b.effects.iter().any(|e| !matches!(e,
        crate::facts::draw_model::EffectKind::ScopeEnd | crate::facts::draw_model::EffectKind::StorageDead))) {
        // (Not a line that names its path already, "On the If path: …".)
        // (lfO, #1884: effects in a let-chain's part are on the path
        // of the parts before it, not the arm's: `take(r)` in `if let
        // Some(x) = o && { take(r); true } && x > 5` runs on the way
        // into the `else` too.)
        let chain: BTreeSet<&String> = b.occurrences.iter().filter_map(|o| body.chain_parts.get(&o.id.occurrence.at)).collect();
        let all_chain = !b.occurrences.is_empty() && b.occurrences.iter().all(|o| body.chain_parts.contains_key(&o.id.occurrence.at));
        let chain_phrase = chain.iter().next().filter(|_| all_chain && chain.len() == 1)
            .map(|words| with_code_spans(&format!("If {words}")));
        let guard_only_arm: Option<((BranchId, usize), &BTreeSet<usize>)> = (!b.occurrences.is_empty()
            && b.occurrences.iter().all(|o| body.guard_arm.contains_key(&o.id.occurrence.at)))
            .then(|| {
                let arms: BTreeSet<&(BranchId, usize)> = b.occurrences.iter().filter_map(|o| body.guard_arm.get(&o.id.occurrence.at)).collect();
                (arms.len() == 1).then(|| (*arms.iter().next().unwrap()).clone())
            }).flatten()
            .and_then(|key| body.guard_bypassed_arms.get(&key).map(|bypassed| (key, bypassed)));
        // (txfix2: an effect of the guard that runs only once the
        // guard turned out false, on a leg past it, is the guard's
        // false path: `x`'s last use in `Some(ref x) if x.is_empty()`
        // when `take(x)` follows in the arm, the drop of the guard's
        // temporary on that edge.)
        let guard_false_qual = guard_only_arm.as_ref().and_then(|((gbr, gidx), _)| {
            let (blocks, words) = body.guard_false_blocks.get(&(gbr.clone(), *gidx))?;
            let on_false = b.occurrences.iter().all(|o| body.guard_arm.get(&o.id.occurrence.at) == Some(&(gbr.clone(), *gidx))
                && blocks.contains(&o.id.occurrence.successor.map_or(o.id.occurrence.at.block, |s| s.block)));
            let arm = body.path_labels.get(gbr).and_then(|labels| labels.get(*gidx)).cloned();
            on_false.then(|| PathQualifier::guard_false_of_arm(words.as_deref().map(with_code_spans).unwrap_or_default(), arm))
        });
        let leg_qual = if let Some(q) = guard_false_qual { Some(q) }
        else if let Some(((ref gbr, gidx), bypassed)) = guard_only_arm {
            let arms = leg_arms(&b.leg);
            let mut fixed: Vec<(BranchId, usize)> = Vec::new();
            for (br, idx) in arms {
                let next = if br == *gbr && bypassed.contains(&idx) { (br, gidx) } else { (br, idx) };
                if !fixed.contains(&next) { fixed.push(next); }
            }
            let labels: Vec<_> = fixed.iter().enumerate()
                .filter(|(i, (branch, _))| !fixed[i + 1..].iter().any(|(b, _)| b == branch))
                .filter_map(|(_, (branch, arm))| body.path_labels.get(branch)?.get(*arm).cloned()).collect();
            if labels.is_empty() { None } else { Some(PathQualifier::from_arm_label(&labels.join(" / "), styled_name_html)) }
        } else { path_qualifier(body, &b.leg) };
        // s4fix1 (Class 1): a pattern binding's scope end on a failing
        // condition/guard leg where the binding was never initialized
        // must never be attributed to `Else` / `_` / whole-condition-false;
        // qualify it by the condition under which the binding was bound.
        let is_scope_drop_only = b.effects.iter().all(|e| matches!(e,
            crate::facts::draw_model::EffectKind::Drop
            | crate::facts::draw_model::EffectKind::ScopeEnd
            | crate::facts::draw_model::EffectKind::StorageDead))
            && !b.drops.iter().any(|d| d.at_reassign);
        let own_locals = boundary_own_locals(&place.locals, b);
        let place_typed = boundary_typed(&body.model.sites.places[place.place_ix.0 as usize].typed, &own_locals);
        let bound_on_leg = !is_scope_drop_only
            || place_typed.is_empty()
            || place_typed.iter().any(|p| bound_place_on_path(body, p, &b.leg));
        let unbound_scope_qual = (!bound_on_leg).then(|| {
            if let Some((words, is_guard)) = place_typed.iter().find_map(|p| body.binding_chain_condition.get(&p.local)) {
                if *is_guard { PathQualifier::guard_false(with_code_spans(words)) }
                else { cond_part_qual(words) }
            } else {
                let plain = format!("If {} was bound and the condition is false", rap.name());
                let styled = format!("If {} was bound and the condition is false", styled_name_html(rap.name()));
                PathQualifier::chain_test(styled, plain)
            }
        });
        metas.resize(lines.len(), LineMeta::default());
        // (txfix23 C030: this boundary is on the body of the `if` whose
        // condition is on its row.)
        let on_body_of_row_if = b.leg.0.last().is_some_and(|(branch, arm)| *arm == 0
            && body.branches.get(branch).is_some_and(|(fork, _)| *fork == Some(b.row)));
        for (line, meta) in lines.iter_mut().zip(&mut metas) {
            if meta.qualifiers.iter().any(PathQualifier::is_arm)
                || (all_chain && (line.starts_with("If ") || meta.qualifiers.iter().any(|q| matches!(q, PathQualifier::Phrase { plain_key, .. } if plain_key.starts_with("If ")))))
            { continue; }
            if let Some(q) = &unbound_scope_qual {
                // (fubatch1 item 7: every drop stated. The binding was
                // bound under the condition the qualifier names, and
                // MIR drops it on this path, `Drop(x)` on the edge
                // where a later part fails: its resource is dropped.)
                let bare = rendered_line(line, meta);
                if bare.trim_end_matches('.').ends_with("goes out of scope")
                    && b.drops.iter().any(|d| !d.at_reassign && d.how == crate::facts::DropHow::Drops)
                {
                    let what = if rap.holds_value() { "value" } else { "resource" };
                    meta.flatten_into(line, format!("{}. Its {what} is dropped.", bare.trim_end_matches('.')));
                }
                if meta.qualifiers.is_empty() {
                    meta.qualifiers.push(q.clone());
                    meta.leg_qualifier = false;
                } else {
                    let base = rendered_line(line, meta);
                    meta.flatten_into(line, base);
                    meta.qualifiers.push(q.clone());
                }
            } else if let Some(phrase) = &chain_phrase {
                let base = rendered_line(line, meta);
                meta.flatten_into(line, crate::svg_generator::svg_frontend::statement::prefix_path(phrase, &base));
            } else if meta.qualifiers.is_empty() {
                if let Some(q) = leg_qual.as_ref().filter(|q| q.is_arm()) {
                    match q {
                        // (txfix23 C030: never the body path of the `if` whose
                        // failure this note describes. A chain part's own
                        // condition, above, still qualifies it.)
                        _ if meta.fail_path_note && on_body_of_row_if => {}
                        // (geo7b: the prefix form, `edge_stub_ends`.)
                        PathQualifier::Arm { plain, styled } if edge_stub_ends.contains(&(cc.lane_at(&b.leg, b.row), b.row)) => {
                            meta.qualifiers.push(PathQualifier::phrase(format!("On the {styled} path"), format!("On the {plain} path"), true));
                            meta.leg_qualifier = false;
                        }
                        // (txfix17: a line that already opens with this
                        // path, "On the If path: …", isn't said on it twice.)
                        PathQualifier::Arm { plain, .. } if crate::svg_generator::svg_frontend::statement::lead_in_names(&rendered_line(line, meta), &format!("On the {plain} path")) => {}
                        PathQualifier::Arm { plain, styled } if meta.compact_arm && matches!(plain.as_str(), "If" | "Else") => {
                            meta.qualifiers.push(PathQualifier::phrase(format!("{styled} branch"), format!("{plain} branch"), false));
                            meta.leg_qualifier = false;
                        }
                        _ => { meta.qualifiers.push(q.clone()); meta.leg_qualifier = true; }
                    }
                } else if let Some(q) = leg_qual.as_ref().filter(|q| q.guard_false_test().is_some()) {
                    meta.qualifiers.push(q.clone());
                    meta.leg_qualifier = false;
                } else {
                    let base = rendered_line(line, meta);
                    meta.flatten_into(line, lead_with_path(body, &b.leg, &base));
                    meta.path_led = Some(base);
                }
            } else {
                let base = rendered_line(line, meta);
                meta.flatten_into(line, lead_with_path(body, &b.leg, &base));
                meta.path_led = Some(base);
            }
        }
    }
    // (sp2, C1113/C1118: a mark on a `let … else`'s own row on the path
    // where its pattern matches, beside this place's mark there on the
    // `else` path: the row is both paths', so its unqualified lines say
    // which, "If the pattern matches".)
    let let_else_match = b.leg.0.last().filter(|(branch, arm)| *arm == 1 && body.let_else_branches.contains(branch)
        && body.branches.get(branch).is_some_and(|(fork, _)| *fork == Some(b.row))
        && place.boundaries.iter().any(|o| o.row == b.row && o.leg.0.contains(&(branch.clone(), 0))));
    if !shared_path && let_else_match.is_some() {
        metas.resize(lines.len(), LineMeta::default());
        for (line, meta) in lines.iter_mut().zip(&mut metas) {
            if meta.qualifiers.is_empty() && !line.starts_with("If ") && !line.starts_with("On ") {
                if let Some(q) = path_qualifier(body, &b.leg) { meta.qualifiers.push(q); }
            }
        }
    }
    let mut slot_condition = None;
    // CR23: the effects of a part of an `if`'s condition that runs
    // only once an earlier part was true or false (`s.value == "a"`
    // in `if y.len() < 10 && s.value == "a"`) say so: no arm's
    // label is their path, and without one they'd read as
    // unconditional. (A let chain's parts keep #969's wording.)
    if !shared_path {
        let acting: Vec<_> = b.occurrences.iter().filter(|o| !matches!(o.id.role,
            crate::facts::draw_model::EffectKind::ScopeEnd | crate::facts::draw_model::EffectKind::StorageDead)).collect();
        let chain: BTreeSet<&String> = acting.iter().filter_map(|o| body.condition_parts.get(&o.id.occurrence.at)).collect();
        if let (Some(words), true) = (chain.first(), chain.len() == 1 && !acting.is_empty()
            && acting.iter().all(|o| body.condition_parts.contains_key(&o.id.occurrence.at))) {
            let cond_q = cond_part_qual(words);
            // The lender and its loan note are appended after the
            // assignment clauses. They describe this same store.
            slot_condition = Some((*words).clone());
            let exit = b.at.and_then(|at| ctx.exit_conditions.borrow().get(&at).cloned());
            metas.resize(lines.len(), LineMeta::default());
            for (line, meta) in lines.iter_mut().zip(&mut metas) {
                if let Some(e) = &exit {
                    if let [PathQualifier::Phrase { text, comma: true, .. }] = meta.qualifiers.as_slice() {
                        if text == e {
                            meta.qualifiers = vec![PathQualifier::phrase(format!("{e} and {}", with_code_spans(words)), format!("{e} and {}", words.replace('`', "")), true)];
                            continue;
                        }
                    }
                    if let Some(rest) = line.strip_prefix(e.as_str()).and_then(|r| r.strip_prefix(", ")) {
                        *line = format!("{e} and {}, {rest}", with_code_spans(words));
                        continue;
                    }
                }
                if meta.qualifiers.is_empty() && !line.starts_with("If ") && !(line.starts_with("On ") && line.contains(" path")) {
                    meta.qualifiers.push(cond_q.clone());
                } else if matches!(meta.qualifiers.as_slice(), [PathQualifier::Phrase { plain_key, .. }] if !plain_key.starts_with("If ") && !(plain_key.starts_with("On ") && plain_key.contains(" path"))) {
                    let base = rendered_line(line, meta);
                    meta.flatten_into(line, base);
                    meta.qualifiers.push(cond_q.clone());
                }
            }
        }
    }
    // D26: an effect that runs only after a `?` succeeded says so:
    // its MIR location is dominated by that `?`'s Continue edge.
    // Effects before the `?` (the call's own borrow) are not.
    if !shared_path {
        use crate::facts::draw_model::EffectKind as K;
        let acting: Vec<_> = b.occurrences.iter().filter(|o| !matches!(o.id.role, K::ScopeEnd | K::StorageDead)).collect();
        // (Only a dot of effects that give a place a value or a
        // loan, and no loan end or last use: those clauses name a
        // use that came before, which this path qualifier would
        // misplace.)
        let labels: Option<Vec<&String>> = (!acting.is_empty() && b.ends.is_empty() && b.last_uses.is_empty() && acting.iter().all(|o|
            matches!(o.id.role, K::Init | K::Move | K::Copy | K::Borrow | K::Repoint | K::ValueTransfer)
            && o.edge == crate::facts::draw_model::EdgeKind::Runtime && o.id.occurrence.exit.is_none()))
            .then(|| acting.iter().map(|o| {
                let at = o.id.occurrence.successor.unwrap_or(o.id.occurrence.at);
                body.try_success.get(&at)
            }).collect::<Option<Vec<_>>>()).flatten()
            .map(|sets| sets.into_iter().flatten().collect());
        if let Some(mut labels) = labels {
            // (Only the `?`s that dominate every effect of the dot.)
            labels.retain(|l| acting.iter().all(|o| {
                let at = o.id.occurrence.successor.unwrap_or(o.id.occurrence.at);
                body.try_success.get(&at).is_some_and(|ls| ls.contains(*l))
            }));
            // (In source order: "successful `?` at L4:C18", then each
            // later one as "`?` at L5:C18".)
            let position = |l: &str| l.rsplit_once(" at L").and_then(|(_, p)| p.split_once(":C"))
                .and_then(|(r, c)| Some((r.parse::<usize>().ok()?, c.parse::<usize>().ok()?))).unwrap_or_default();
            labels.sort_by_key(|l| position(l)); labels.dedup();
            if !labels.is_empty() {
                let parts: Vec<String> = labels.iter().enumerate()
                    .map(|(i, l)| if i == 0 { (*l).clone() } else { l.trim_start_matches("successful ").to_owned() }).collect();
                // (fx5: all words, with the `?` in backticks as elsewhere in
                // the tooltips; no code font around the sentence's words.)
                let label_text = and_list(&parts);
                let phrase = format!("the {label_text} path");
                metas.resize(lines.len(), LineMeta::default());
                for (line, meta) in lines.iter_mut().zip(&mut metas) {
                    if meta.qualifiers.iter().any(|q| matches!(q, PathQualifier::Arm { plain, .. } if plain.contains("successful `?`"))) || line.contains("successful `?`") { continue; }
                    if meta.qualifiers.is_empty() { meta.qualifiers.push(PathQualifier::arm(label_text.clone(), label_text.clone())); meta.leg_qualifier = true; }
                    else { let base = rendered_line(line, meta); meta.flatten_into(line, crate::svg_generator::svg_frontend::statement::prefix_path(&format!("On {phrase}"), &base)); }
                }
            }
        }
    }
    // Keep the two reads of a final range on its existing arm dot.
    // Both MIR occurrences stay attached. A comparison that can fall
    // through to a later candidate stays on its original path.
    let range_lane = || {
        if !crate::text_oracle::v2::enabled() || events != ["duplicate"] || b.structure != "row"
            || b.effects.len() != 1 || !b.effects.contains(&Fx::Copy)
        {
            return None;
        }
        let &upper = body.fallback_bounds.get(&b.at?)?;
        let peer = place.boundaries.iter().find(|o| o.at == Some(upper) && o.row == b.row && o.structure == "row"
            && o.selection.is_dot() && o.effects.len() == 1 && o.effects.contains(&Fx::Copy))?;
        let &(key, index) = peer.leg.0.last()?;
        let branch = plan.get(&key)?;
        // A shared fork or arm row already groups tests from
        // different candidates. Do not split that group.
        if branch.fork == Some(b.row) || branch.arms.iter().any(|arm| {
            arm.index != index && arm.rows.is_some_and(|(lo, hi)| lo <= b.row && b.row <= hi)
        }) {
            return None;
        }
        (branch.divides() && branch.lane.as_ref() == Some(&lane)
            && body.match_branches.contains(&key) && body.committed.contains(&(key, index, upper.block))
            && arm_lane(&lane, &key, index) == peer.leg && cc.text_lane_at(&peer.leg, peer.row) == peer.leg)
            .then(|| peer.leg.clone())
    };
    let lane = range_lane().unwrap_or(lane);
    let (lane, mark) = if matches!(b.structure, "fork" | "join") {
        // The lane its own branch leaves (the boundary names the
        // branch: two can fork or join on one row).
        match b.branch.as_ref().filter(|key| forked.contains(key)).and_then(|key| Some((key, plan.get(key)?.lane.clone()?))) {
            Some((key, lane)) => (lane, Some((b.structure == "join", key.clone()))),
            // (A join that changes a place the branch doesn't
            // divide: a dot on the lane it is on.)
            None if b.structure == "join" && b.changed => (lane, None),
            // (Or one whose paths include one that left before it,
            // where a stroke arrives and none goes on from it to
            // carry that, P5's continuing-stroke explanation: the
            // place's line ends there, a scope end on the join's
            // row. Not where no line arrives: no loose dot.)
            // (Or one on the row of another mark of the lane, the
            // leaving path's own exit dot: the explanation joins it.)
            None if b.structure == "join" && (place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.to == b.row)
                    && !l.spans.iter().any(|sp| sp.from == b.row))
                    || place.boundaries.iter().any(|o| o.row == b.row && !std::ptr::eq(o, b) && !o.effects.is_empty()
                        && o.selection.is_dot() && cc.text_lane_at(&o.leg, o.row) == lane))
                && b.branch.as_ref().and_then(|key| body.branch_hirs.get(key)).and_then(|h| vd.state_table.join_cell(body.function.body, *h, &body.model.sites.places[place.place_ix.0 as usize].typed))
                    .is_some_and(|jc| !jc.leaving_moves.is_empty() || jc.has_leaving_paths) => (lane, None),
            None => { cc.skipped(b, "branch_not_dividing"); return }
        }
    } else { (lane, None) };
    // A committed irrefutable binding can be scoped to its enclosing
    // match even when it consumes its operand on just one remaining arm.
    // Use that arm for the dot and the arrow anchored at its effect site.
    // Keep the route of the earlier pattern tests and loan ends intact.
    let placement = || {
        if !crate::text_oracle::v2::enabled()
            || mark.is_some()
            || !["move", "duplicate", "static_lend", "mutable_lend"].iter().any(|e| events.contains(e))
        {
            return None;
        }
        let &(key, index) = body.model.committed_arms.get(&b.at?)?;
        let branch = plan.get(&key)?;
        if !branch.divides() || branch.lane.as_ref() != Some(&lane) {
            return None;
        }
        // When two distinct committed moves already have separate
        // incoming strokes on this row, each has a unique endpoint.
        // The move in a final irrefutable arm may still carry the
        // enclosing match's leg.
        if branch.arms.iter().any(|a| {
            a.index != index && a.rows.is_some_and(|(lo, hi)| lo <= b.row && b.row <= hi)
        }) {
            let incoming = |id| {
                let l = arm_lane(&lane, &key, id);
                place.plan.lanes.get(&l).is_some_and(|path| path.spans.iter().any(|s|
                    !s.jump && s.from < b.row && s.to == b.row && has_value(&s.state)))
            };
            if events != ["move"] || !incoming(index)
                || !place.boundaries.iter().any(|p| {
                    p.row == b.row && p.at != b.at && (p.effects.contains(&Fx::Move)
                        || (p.effects.is_empty() && b.effects.is_empty() && p.changed && b.changed
                            && p.attachment == Some(crate::facts::draw_model::Attachment::Place)
                            && p.attachment == b.attachment && p.at.is_some_and(|a| body.model.committed_arms.contains_key(&a))))
                        && p.leg.0.last().is_some_and(|&(k, i)| k == key && i != index
                            && p.leg == arm_lane(&lane, &k, i) && incoming(i))
                })
            {
                return None;
            }
        }
        // A borrow and a copy sharing one column and pattern are one
        // effect group. Never move just the copy onto the later release.
        // (A `ref` binding's borrow of the same arm moves along with it.)
        if place.boundaries.iter().any(|other| {
            other.row == b.row && other.effects.contains(&Fx::Borrow)
                && !other.at.is_some_and(|a| body.model.committed_arms.get(&a) == Some(&(key, index)))
                && cc.text_lane_at(&other.leg, other.row) == lane
        }) {
            return None;
        }
        let arm = arm_lane(&lane, &key, index);
        (place.plan.lanes.contains_key(&arm) && anchors.x_of(&lane) != anchors.x_of(&arm)).then_some(arm)
    };
    let lane = cc.guard_exit.as_ref().and_then(|p| p.release_on(b))
        .or_else(placement).unwrap_or(lane);
    // V2 uses the dot's member identities to match an exit to its
    // compiler boundary, even when no contract census was requested.
    if recording || crate::text_oracle::v2::enabled() {
        members.entry((lane.clone(), b.row)).or_default().push(b);
    }
    if !slot_store.is_empty() || !hold_ids.is_empty() || !stored_refs.is_empty() {
        // Several stores may share a mark. Only a common condition
        // can qualify the combined contents and holder statements.
        cs.slot_conditions.entry((lane.clone(), b.row))
            .and_modify(|old| { if *old != slot_condition { *old = None; } })
            .or_insert(slot_condition);
    }
    if !slot_store.is_empty() { slot_stores.entry((lane.clone(), b.row)).or_insert(slot_store); }
    if !hold_ids.is_empty() { slot_hold_ids.entry((lane.clone(), b.row)).or_default().extend(hold_ids); }
    if !stored_refs.is_empty() {
        let acc = slot_stored_refs.entry((lane.clone(), b.row)).or_default();
        for sr in stored_refs {
            if let Some(existing) = acc.iter_mut().find(|e| e.component == sr.component) {
                existing.optional |= sr.optional;
                for t in sr.targets {
                    if !existing.targets.contains(&t) { existing.targets.push(t); }
                }
            } else {
                acc.push(sr);
            }
        }
    }
    let entry = at.entry((lane, b.row)).or_default();
    if events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope")) {
        entry.scope_legs.push((b.leg.clone(), lines.clone(), boundary_own_locals(&place.locals, b)));
    }
    for e in events { if !entry.events.contains(&e) { entry.events.push(e); } }
    entry.ends.extend(b.ends.iter().copied());
    // (A loan clause is per loan, by id: the text alone never says
    // two loans are one. A clause's loan is the loan effect at its
    // own MIR occurrence (its `LineKey`) that restricts this
    // column; a clause with no single such loan stays as it is.)
    let position = |loan: usize| vd.state_table.loan(body.function, loan).filter(|l| l.line > 0).map(|l| format!("L{}:C{}", crate::row_space::shown_line(l.line), l.col));
    let holders = |set: &BTreeSet<usize>| -> Option<BTreeSet<PlaceId>> {
        let mut all = set.iter().map(|&loan| vd.state_table.loan(body.function, loan).map(|info| info.direct_holders.clone()));
        let first = all.next()??;
        all.all(|h| h.as_ref() == Some(&first)).then_some(first).filter(|h| !h.is_empty())
    };
    let same_holders = |a: &BTreeSet<usize>, b: &BTreeSet<usize>| holders(a).is_some() && holders(a) == holders(b);
    metas.resize(lines.len(), LineMeta::default());
    for ((l, key), meta) in lines.into_iter().zip(keys).zip(metas) {
        let remaining_keep = key.is_some_and(|(_, _, phase)| phase == 1)
            && l.starts_with("The borrow checker keeps ")
            && l.ends_with(" is in use.");
        let is_last_use = matches!(meta.kind, StmtKind::LastUseIn { is_ref: true, .. });
        let loans: BTreeSet<usize> = key.filter(|_| (l.contains("borrow") || is_last_use) && !remaining_keep).into_iter().flat_map(|(x, y, phase)|
            body.model.effect_ids.iter().filter(move |(id, _)| body.model.exec_key(id.occurrence.at) == (x, y)
                && match phase {
                    0 => id.role == crate::facts::draw_model::EffectKind::Borrow,
                    1 => matches!(id.role, crate::facts::draw_model::EffectKind::BorrowEnd | crate::facts::draw_model::EffectKind::HoldEnd),
                    _ => false,
                }).filter_map(|(id, _)| match &id.slot { crate::facts::draw_model::EffectSlot::Loan(l) => Some(l.loan), _ => None }))
            .filter(|&loan| vd.state_table.loan(body.function, loan).is_some_and(|info|
                registered_places(vd, body.function.body, rap).iter().any(|p|
                    info.columns.contains(p) || (is_last_use && info.direct_holders.contains(p)))))
            .collect();
        if loans.len() == 1 {
            // Two issues on mutually exclusive arms can share a mark
            // and a recipient. Their source positions aren't universal.
            let alternative = |other: &BTreeSet<usize>| {
                let issue = |set: &BTreeSet<usize>| vd.state_table.loan(body.function, *set.first()?)?.issue;
                issue(other).zip(issue(&loans)).is_some_and(|(x, y)| {
                    let order = &body.model.exec_order;
                    !order.can_reach(x, y) && !order.can_reach(y, x)
                })
            };
            entry.add_loan_line(l, key, meta, &loans, &position, &same_holders, &alternative);
        } else { entry.add_line_meta(l, key, meta); }
    }
    entry.drop |= draw_drop;
    entry.at.extend(b.at);
    entry.projected_access |= b.assigned_part.is_some();
    entry.identity.boundary(&body.model, b);
    for effect in &stated_effects { entry.identity.effect(effect.clone()); }
    for (local, end) in &identity_ends { entry.identity.extend(&scope_end_identity(&body.model, *local, end)); }
    for end in stated_ends { if !entry.stated_ends.contains(&end) { entry.stated_ends.push(end); } }
    if let Some(m) = &mark { if !entry.marks.contains(m) { entry.marks.push(m.clone()); } }
    if entry.mark.is_none() { entry.mark = mark; }
}

/// Stage 2c: removes empty join dots and attaches return-path, drop-residual,
/// and off-path release-note clauses to `cs.at`.
fn attach_column_returns_and_release_notes(
    cc: &ColCtx<'_>,
    vd: &VisualizationData,
    _ctx: &Ctx<'_>,
    cs: &mut ColState<'_>,
) {
    let body = cc.body;
    let place = cc.place;
    let rap = cc.rap;
    let plan = cc.plan;
    let census = cc.census;
    let body_ix = cc.body_ix;
    let at = &mut cs.at;
    // An arm whose place's scope ends on its branch's join row (a
    // binding a let-chain's condition makes, dropped as the arm or the
    // failed condition leaves): its lane ends at that dot, with no
    // slant to the join. A join every arm's lane ends before, or at
    // such a dot, joins nothing: no join dot either.
    let ends_at = |at: &BTreeMap<(Leg, usize), DotEntry>, lane: &Leg, row: usize| at.get(&(lane.to_owned(), row))
        .is_some_and(|e| e.events.iter().any(|ev| matches!(*ev, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "temporary_drop")));
    // (No fork is drawn there either.)
    at.retain(|(lane, row), e| e.events != ["branch"] || {
        let mut here = plan.iter().filter(|(_, b)| b.forks && b.fork == Some(*row) && b.lane.as_ref() == Some(lane)).peekable();
        here.peek().is_none() || here.any(|(key, _)| { let other = cc.exits_on_another_lane(key, None); other.is_empty() || other.contains(&false) })
    });
    let empty_joins: Vec<((Leg, usize), Option<BranchId>)> = at.iter().filter(|(_, e)| e.events == ["branch_join"])
        .filter_map(|((lane, row), e)| {
            let key = e.mark.as_ref().filter(|(join, _)| *join)?.1.clone();
            let pb = plan.get(&key)?;
            let reaches = pb.arms.iter().any(|a| {
                let arm = arm_lane(pb.lane.as_ref().unwrap_or(&Leg::default()), &key, a.index);
                place.plan.lanes.get(&arm).is_some_and(|l| l.spans.iter().any(|sp| sp.to >= *row)) && !ends_at(&at, &arm, *row)
            });
            let all_end = pb.arms.iter().any(|a| ends_at(&at, &arm_lane(pb.lane.as_ref().unwrap_or(&Leg::default()), &key, a.index), *row));
            // The last use on every incoming edge can precede a
            // nested join. Do not leave an isolated reference dot
            // with no interval, effect or reachable continuation.
            let retired = crate::text_oracle::v2::enabled() && !lane.0.is_empty()
                && !e.drop && e.at.is_empty() && e.identity.effects.is_empty()
                && pb.join_cell.as_ref().is_some_and(|st| st.reference_live == Some(false)
                    && st.init == crate::facts::table::Init::Own)
                && !place.plan.lanes.get(lane).is_some_and(|l| l.spans.iter()
                    .any(|s| s.from <= *row && s.to >= *row));
            (!reaches && (retired || all_end && !pb.join_cell.as_ref().is_some_and(has_value)))
                .then(|| ((lane.clone(), *row), retired.then_some(key)))
        }).collect();
    for (k, retired) in empty_joins {
        if let Some(e) = at.remove(&k) {
            if let Some(id) = retired { cs.retired_joins.insert(id); }
            if census {
                for t in e.identity.effect_tokens() { eprintln!("RV3_ORIGIN\t{}\t{}\t{}\t{}\t{t}\tskipped:empty_join\t{}", body.model.function, rap.name(), k.1, k.0, sites_token(body_ix, &e.identity.sites)); }
            }
        }
    }
    // The negative return clause belongs to the particular MIR return
    // operand, driven directly from `tcx.fn_sig` (`body.tied_ref_params`).
    for path in &body.model.return_paths {
        for (&local, (lifetime, inputs)) in &body.tied_ref_params {
            if !place.locals.contains(&local) || path.arguments.contains(&Some(local)) { continue; }
            // The legacy signature note alone would create an empty
            // dot in V2. An unused input has no use at this return
            // expression. Keep other events and the actual scope end.
            let lane = cc.lane_at(&path.leg, path.row);
            if lane.is_empty() && unused_parameter(cc).is_some_and(|(cut, ..)| cut == path.row)
                && !at.contains_key(&(lane.clone(), path.row))
            {
                continue;
            }
            let text = crate::svg_generator::hover_messages::event_dot_tied_param_note(rap.name(), lifetime, inputs.clone());
            let (line, meta) = match path_qualifier(body, &path.leg) {
                Some(q) => (text, LineMeta::qual(q)),
                None => (on_path(body, &path.leg, text), LineMeta::default()),
            };
            let entry = at.entry((lane, path.row)).or_default();
            if !entry.events.contains(&"tied_input") { entry.events.push("tied_input"); }
            let meta = LineMeta { signature_note: true, ..meta };
            entry.add_line_meta(line, Some({ let (x, y) = body.model.exec_key(path.at); (x, y, 0) }), meta);
            entry.at.insert(path.at);
            // (Task A: the place's own observation where this return
            // statement runs, on its path.)
            let arms = leg_arms(&path.leg);
            let own: Vec<SiteId> = body.model.sites.of_place(place.place_ix).filter(|site| matches!(site.origin, SiteOrigin::Mir { point, phase: crate::facts::draw_model::sites::Phase::Output, .. } if point == SegmentPoint::After(path.at))
                && body.model.sites.routes[site.route.0 as usize].raw.iter().map(|a| (a.branch.clone(), a.index)).eq(arms.iter().cloned()))
                .map(|site| site.id).collect();
            if own.is_empty() { entry.identity.origin("teaching:tied_param_note"); }
            for site in own { entry.identity.site(site); }
        }
    }
    // D49 (lfG2): a staged temporary holding this place's moved value
    // that an exit drops before the value it was staged for is built
    // (`scope::Residual`), stated on this place's mark on the exit's
    // row (its exit mark, where it has one). The exit drops what was
    // moved there, not this place: no triangle for it.
    for r in place.locals.iter().flat_map(|&l| body.drops.residuals_of(l, rap.name())) {
        let Some(b) = place.boundaries.iter().filter(|o| o.row == r.row && crate::facts::draw_model::painted(o, plan))
            .max_by_key(|o| (o.drops.iter().any(|d| d.occurrence.exit == Some(r.exit)), !matches!(o.structure, "fork" | "join"))) else { continue };
        let Some(entry) = at.get_mut(&(mark_lane(plan, b), r.row)) else { continue };
        // (Not where the mark states the temporary's drop itself.)
        let drops: Vec<_> = body.model.drop_records.iter().filter(|d| d.temporary && d.place.local == r.temp && d.id.occurrence.exit == Some(r.exit)).collect();
        if drops.iter().any(|d| entry.identity.effects.contains(&d.id)) { continue; }
        let noun = if r.resource { "resource" } else { "value" };
        let n = styled_name_html(rap.name());
        let text = if body.exits.get(&r.row).is_some_and(|exits| exits.iter().any(|e| matches!(e, Exit::Try))) {
            format!("If the `?` here returns early, it drops the {noun} moved from {n} into the temporary. If the `?` succeeds, that {noun} isn't dropped by the `?`.")
        } else {
            format!("On the early exit here, the temporary holding the {noun} moved from {n} is dropped.")
        };
        if !entry.lines.contains(&text) { entry.add_line(text, None); }
        if !entry.events.contains(&"owner_drop_if_try_returns") { entry.events.push("owner_drop_if_try_returns"); }
        for d in drops { entry.identity.effect(d.id.clone()); }
    }
    // D10/D12: an end on an alternative path is stated on the lender,
    // without an arrow that would claim the live holder acts here.
    for note in &body.model.release_notes {
        let Arrow::Release { lender: Some(Lender::Column(lender @ Endpoint::Place(_)) | Lender::Deref(lender @ Endpoint::Place(_))), loan, row, .. } = &note.arrow else { continue };
        if !body.model.endpoint_is(lender, place) { continue; }
        let info = vd.state_table.loan(body.function, *loan);
        let kind = info.and_then(crate::svg_generator::hover_messages::loan_kind_word)
            .map_or(String::new(), |kind| format!(" {kind}"));
        let target = if matches!(&note.arrow, Arrow::Release { lender: Some(Lender::Deref(_)), .. }) {
            crate::facts::place_wording::data_behind(&styled_name_html(body.model.endpoint_wording(lender)))
        } else { styled_name_html(body.model.endpoint_wording(lender)) };
        let target = info.and_then(|info| info.projected.as_ref().or(info.payload.as_ref().filter(|_| info.guard.is_some())))
            .map(crate::svg_generator::hover_messages::projected_place_html).unwrap_or_else(|| {
                if info.is_some_and(|info| note.ends.iter().filter_map(|&i| body.model.ends[i].borrowed.as_ref()).filter_map(|p| body.model.column_id(p)).any(|p| info.part_of.contains(p))) { format!("a part of {target}") }
                else { target }
            });
        // The holder the facts prove holds this loan where it ends is
        // named even when it is no longer live there: the note is on the
        // lender and claims nothing of the holder's own row (D12).
        let proven: BTreeSet<&str> = note.ends.iter().flat_map(|&i| &body.model.ends[i].holders)
            .filter(|h| h.proven).map(|h| h.place.name.as_str()).collect();
        let named = match &note.arrow {
            Arrow::Release { holder: Some(holder), .. } if note.holder_proven => Some(body.model.endpoint_wording(holder)),
            _ => (proven.len() == 1 && note.ends.iter().all(|&i| body.model.ends[i].holders.iter().any(|h| h.proven)))
                .then(|| proven.first().copied()).flatten(),
        };
        // (G3: each end's own path, else its leg's innermost written
        // arm; a macro's own branch has no label.)
        let paths: BTreeSet<Option<String>> = note.ends.iter().map(|&i| {
            let end = &body.model.ends[i];
            // A matching pattern doesn't imply that a later ? returned
            // early. The residual arm owns this release's successor.
            if let Some(exit) = body.model.exit_points.iter().find(|x|
                x.kind == crate::facts::draw_model::ExitKind::Try
                && x.target == crate::facts::draw_model::exits::ExitTarget::Return
                && end.path.as_ref().is_some_and(|p| p.kind == crate::facts::draw_model::PathKind::Chain)
                && end.occurrence.successor.is_some_and(|to| x.own.iter().any(|loc| loc.block == to.block && loc.statement_index >= to.statement_index))) {
                let (line, col) = exit.written;
                return Some(format!("If the `?` at L{}:C{col} returns early", crate::row_space::shown_line(line)));
            }
            end_path_words(body, end, end.row).or_else(|| leg_arms(&end.leg).into_iter().rev()
                .find_map(|(branch, arm)| body.path_labels.get(&branch)?.get(arm).cloned())
                .map(|label| crate::svg_generator::hover_messages::on_arm_path(&label, crate::svg_generator::hover_messages::escape_tooltip_name)))
        }).collect();
        use crate::facts::draw_model::ReleaseCondition;
        let exhausted = note.ends.iter().all(|&i| body.model.ends[i].why.iter().any(|w| matches!(w, crate::facts::draw_model::EndWhy::Exhausted(_))));
        let (condition_qual, condition_inline): (Option<PathQualifier>, Option<String>) = match (note.condition, paths.first()) {
            // (F2: the guard by its source, where the loan is its binding's.)
            (ReleaseCondition::MatchGuardFails, _) => match info.and_then(|i| i.guard.as_ref()) {
                Some((_, Some(test))) => (None, Some(with_code_spans(&format!("If the guard `{test}` is false")))),
                _ => (Some(PathQualifier::phrase("If this match guard fails", "If this match guard fails", true)), None),
            },
            (ReleaseCondition::MacroAlternative, _) => (Some(PathQualifier::branch_on("On an alternative path inside this macro invocation", "On an alternative path inside this macro invocation", true)), None),
            (ReleaseCondition::Alternative, Some(Some(words))) if paths.len() == 1 => {
                if let Some(site) = words.strip_prefix("On the early-return ") {
                    (Some(PathQualifier::early_return(early_return_site(site), words.clone(), true, true)), None)
                } else {
                    (None, Some(words.clone()))
                }
            }
            // (bkfix2 6: a `for` loop's iterator's loan, ending on the
            // loop's exit edge, by that path: Book c4_07 bytes@L3.)
            (ReleaseCondition::Alternative, _) if exhausted && !note.ends.is_empty() => (None, Some("When the iterator runs out of items".to_owned())),
            (ReleaseCondition::Alternative, _) => (Some(PathQualifier::branch_on("On an alternative control-flow path from this row", "On an alternative control-flow path from this row", true)), None),
        };
        // (D41.1: a macro's own panicking leg, `assert_eq!`'s failure
        // path, is unwind narration.)
        // The unwind a failed check starts runs its cleanup blocks.)
        let panic = matches!(note.condition, ReleaseCondition::MacroAlternative)
            && !note.ends.is_empty() && note.ends.iter().all(|&i| on_panic_leg(body, &body.model.ends[i]));
        // (A loan that ends on this row on the leg that goes on too: what
        // the note says holds on every path, with no condition.)
        // (Both the loan's end, not a holder's stop with the loan going on
        // through another holder.)
        use crate::facts::draw_model::EndReason as Why;
        let ends_too = |end: &crate::facts::draw_model::EndOccurrence, o: &crate::facts::draw_model::EndOccurrence|
            o.loan == end.loan && o.row == end.row && !on_panic_leg(body, o) && o.reason == Why::LoanEnds && end.reason == Why::LoanEnds;
        let everywhere = panic && note.ends.iter().all(|&i| body.model.ends.iter().any(|o| ends_too(&body.model.ends[i], o)));
        let apply_cond_clauses = |mut clauses: Vec<Clause>, stmt_kind: StmtKind| -> (String, LineMeta) {
            let mut meta = LineMeta { panic_leg: !everywhere && panic && !unwind_notes(), ..LineMeta::default() };
            if !everywhere {
                if let Some(q) = &condition_qual { meta.qualifiers.push(q.clone()); meta.kind = stmt_kind; }
                else if let Some(prefix) = &condition_inline { if let Some(first) = clauses.first_mut() { first.text = format!("{prefix}, {}", lower_first(&first.text)); } }
                else { meta.kind = stmt_kind; }
            } else { meta.kind = stmt_kind; }
            let text = render_clauses(&clauses);
            if clauses.len() > 1 { meta.clauses = clauses; }
            (text, meta)
        };
        let apply_cond = |text: String, stmt_kind: StmtKind| apply_cond_clauses(vec![Clause::new(text)], stmt_kind);
        let whose = named.map_or_else(|| "The".to_owned(), |holder| format!("{}'s", styled_name_html(holder)));
        let main_kind = if named.is_none() && info.and_then(crate::svg_generator::hover_messages::loan_kind_word).is_some() {
            StmtKind::LoanNoLongerRestricts { place: strip_html_spans(&target), mutable: info.is_some_and(|i| i.kind.is_exclusive()) }
        } else { StmtKind::Plain };
        // (fubatch3 item 3: a two-phase borrow that ends on a path its
        // call never reaches, `out.push(a.parse()?)`'s early return, was
        // only reserved there: no borrow started, and that call took
        // none. Its reservation is what ends.)
        let reserved = !note.ends.is_empty() && note.ends.iter().all(|&i| body.model.ends[i].reserved_only);
        let reserving_call = reserved.then(|| vd.state_table.loan(body.function, *loan).and_then(|i| i.to_call.as_ref().map(|c| c.trim_end_matches("()").to_owned()))
            .or_else(|| loan_call(body, *loan)).filter(|c| !c.starts_with("closure "))
            .map(|call| protocol_construct(body, *loan).map_or_else(|| styled_name_html(&call), |c| with_code_spans(&c)))).flatten();
        let scope_reborrow_kill = !reserved
            && matches!(&note.arrow, Arrow::Release { lender: Some(Lender::Deref(_)), .. })
            && !note.ends.is_empty()
            && note.ends.iter().all(|&i| place.locals.iter().any(|local|
                body.scope_end_sites.get(local).is_some_and(|sites| sites.contains(&body.model.ends[i].occurrence.at))));
        let main_kind = if reserved || scope_reborrow_kill { StmtKind::Plain } else { main_kind };
        // A single conditional release mark can end distinct loans
        // of one lender. The source span labels the already resolved
        // loan, it never selects one.
        let site = info.filter(|i| note.ends.iter().any(|&idx| {
            let end = &body.model.ends[idx];
            body.model.ends.iter().any(|e| e.loan != i.loan && e.borrowed == end.borrowed
                && e.occurrence == end.occurrence && (e.issued_on_some_paths || end.issued_on_some_paths))
        })).map(|i| format!(" made at L{}:C{}", crate::row_space::shown_line(&i.line), i.col)).unwrap_or_default();
        let main_clauses = if reserved {
            crate::svg_generator::hover_messages::reservation_ends(&target, reserving_call.as_deref(), &kind).into_iter().map(Clause::new).collect()
        } else if scope_reborrow_kill {
            let r_html = styled_name_html(body.model.endpoint_wording(lender));
            let end_ats: BTreeSet<_> = note.ends.iter().map(|&i| body.model.ends[i].occurrence.at).collect();
            let continuing: BTreeSet<String> = info.into_iter().flat_map(|i| &i.made_through).copied()
                .filter(|&p| !body.model.ends.iter().any(|o| o.loan == p && end_ats.contains(&o.occurrence.at)))
                .filter_map(|p| vd.state_table.loan(body.function, p))
                .filter(|i| !i.lender.starts_with('*') && i.lender != body.model.endpoint_wording(lender))
                .map(|i| i.reference_phrase.as_ref().map_or_else(|| styled_name_html(&i.lender), PlacePhrase::to_html))
                .collect();
            let mut held: Vec<String> = note.ends.iter()
                .flat_map(|&i| end_holder_names(body, &vd.state_table, &body.model.ends[i]))
                .filter_map(|h| shown(&h))
                .filter(|h| h != rap.name())
                .collect();
            held.sort();
            held.dedup();
            // (txfix12: `StorageDead(r)` ends r and the loan's restriction
            // through r, not the reborrowed reference: that is in a holder
            // whose region is live here (or the loan would have ended at its
            // last use), `Some(r2)` in y, `M(r)` in m.0, `&mut *alias`
            // returned. Never "the reborrow ends".)
            let whose_lc = if named.is_some() { whose.clone() } else { "the".to_owned() };
            let lives = if held.is_empty() { format!("outlives {r_html}") }
                else { format!("lives on in {}", held.iter().map(|h| styled_name_html(h)).collect::<Vec<_>>().join(" or ")) };
            let mut clauses = vec![Clause::new(format!("{r_html} goes out of scope, so the borrow checker no longer tracks {whose_lc}{kind} reborrow through {r_html}; the reference it made {lives}."))];
            if !continuing.is_empty() {
                clauses.push(Clause::new(format!("The underlying borrow of {} continues.", and_list(&continuing.into_iter().collect::<Vec<_>>()))));
            }
            clauses
        } else {
            let still_live = note.ends.iter().any(|&i| body.model.ends[i].issued_on_some_paths && body.model.ends[i].released_after_issue);
            if still_live {
                vec![Clause::new(if named.is_none() {
                    format!("Any still-live{kind} borrow of {target}{site} ends here.")
                } else {
                    format!("If {whose}{kind} borrow of {target}{site} is still live, it ends here.")
                })]
            } else {
                vec![
                    Clause::new(if note.ends.iter().any(|&i| body.model.ends[i].issued_on_some_paths) {
                        format!("{whose}{kind} borrow of {target}{site} ends here on the paths where it was made, so that loan no longer restricts access.")
                    } else {
                        format!("{whose}{kind} borrow of {target}{site} ends, so that loan no longer restricts access.")
                    }),
                    Clause::new("Ending the borrow does not move the borrowed data."),
                ]
            }
        };
        // R1 (lfD): an end another mark of this place states, by its
        // effect (the same MIR edge, so the same path; a `for` loop's
        // exit row for its `None` edge), gets no second mark; nor, for
        // the iterator's ends there, a second statement on the release
        // mark of its own row, which says the iterator ran out.
        let mut own = MarkIdentity::default();
        for &index in &note.ends { own.end(&body.model, index); }
        if !own.effects.is_empty() && at.iter().any(|((_, r), e)| (r != row || exhausted && e.events.iter().any(|ev| ev.ends_with("_reacquire")))
            && !e.events.contains(&"conditional_release")
            && own.effects.iter().all(|t| e.identity.effects.contains(t))) { continue; }
        let leg = cc.lane_at(&note.leg, *row);
        let entry = at.entry((leg, *row)).or_default();
        // (Its identity: the loan ends it states, and the lender's own
        // observation of each end's sample.)
        for &index in &note.ends {
            entry.identity.end(&body.model, index);
            let sample = body.model.ends[index].sample;
            if let Some(&out) = body.model.sites.sample_sites(place.place_ix, sample).last() { entry.identity.site(out); }
        }
        // (Said with no condition, the note states the same loan's end on
        // the leg that goes on too.)
        if everywhere {
            for &index in &note.ends {
                let end = &body.model.ends[index];
                for (other, o) in body.model.ends.iter().enumerate() {
                    if ends_too(end, o) { entry.identity.end(&body.model, other); }
                }
            }
        }
        if !entry.events.contains(&"conditional_release") { entry.events.push("conditional_release"); }
        entry.ends.extend(note.ends.iter().copied());
        // (An end runs after the statement it follows, `LineKey`.)
        let key = note.ends.iter().map(|&i| { let (x, y) = body.model.exec_key(body.model.ends[i].occurrence.at); (x, y, 1) }).min();
        use crate::facts::claims::fam1::P;
        let tag = |meta: &mut LineMeta, end: &crate::facts::draw_model::EndOccurrence, pred, local, slot: &str| {
            if let Some(reg) = &body.claims {
                let prefix = (!everywhere).then(|| condition_inline.clone()).flatten().unwrap_or_default();
                let id = reg.note(&body.model,end,pred,local,slot,Some(prefix));
                if let Some(c) = meta.clauses.first_mut() { c.tokens.0.push(id) } else { meta.tokens.push(id) }
            }
        };
        let (mline, mut mmeta) = apply_cond_clauses(main_clauses, main_kind);
        if !reserved && !scope_reborrow_kill {
            for &index in &note.ends {
                let end = &body.model.ends[index];
                if let Some(p) = lender.place() {
                    tag(&mut mmeta, end, P::End, p.local, &target);
                }
            }
        }
        entry.add_line_meta(mline, key, mmeta);
        for &index in &note.ends {
            let end = &body.model.ends[index];
            if end.remaining.as_ref().is_some_and(|loans| !loans.is_empty()) {
                let live = if end.remaining_maybe { "may still be live" } else { "is still live" };
                let (text, meta) = apply_cond(format!("Another loan of {target} {live}."), StmtKind::Plain);
                entry.add_line_meta(text, None, meta);
            }
            // (REL.C3: whose last use or store ends it, `EndWhy`.)
            use crate::facts::draw_model::EndWhy;
            let mut said_holder = named.is_some() || scope_reborrow_kill;
            for why in end.why.iter().filter(|why| !scope_reborrow_kill && matches!(why, EndWhy::LastUse(..) | EndWhy::LastUsedAt(..) | EndWhy::Named(..) | EndWhy::Unused(_) | EndWhy::Replaced(_) | EndWhy::Overwritten(_) | EndWhy::Dead(_) | EndWhy::Held(_) | EndWhy::Dropped(..) | EndWhy::TupleWhole(..) | EndWhy::Killed(..))) {
                let Some((text, wk)) = end_why_stmt(body, &vd.state_table, why, end, &body.model.sites.places[place.place_ix.0 as usize].typed, *row) else { continue };
                said_holder = true;
                let (text, mut meta) = apply_cond(text, wk);
                let reason = match why {
                    EndWhy::Held(h) => Some((P::Held,h)),
                    EndWhy::Dead(h) => Some((P::Stops,h)),
                    EndWhy::LastUse(h,_) | EndWhy::Named(h,_) | EndWhy::LastUsedAt(h,_) => Some((P::LastHolderUse,h)),
                    _ => None,
                };
                if let Some((pred,h)) = reason { tag(&mut meta,end,pred,h.id().local,&h.name); }
                entry.add_line_meta(text, None, meta);
            }
            // (tr2: whose borrow it was, where nothing above says: the
            // end's holders the facts prove held it.)
            if !said_holder {
                let mut held: Vec<String> = end_holder_names(body, &vd.state_table, end).iter()
                    .filter_map(|h| shown(h)).filter(|h| h != rap.name()).collect();
                held.dedup();
                if !held.is_empty() {
                    let who = held.iter().map(|h| styled_name_html(h)).collect::<Vec<_>>().join(" or ");
                    let issue = vd.state_table.loan(body.function, end.loan).and_then(|i| i.issue);
                    let known = issue.is_some_and(|issue| end.holders.iter().all(|h|
                        body.flow.references.proves_read(&h.place.id(), issue, h.last_at)));
                    let reason = if known { format!("{who} held this borrow.") }
                        else if held.len() == 1 && body.model.stored_in_receiver.get(&end.loan).is_some_and(|stores|
                            stores.iter().any(|s| !s.straight
                                && end.holders.iter().all(|h| h.place.id() == s.place)
                                && match &end.endpoint {
                                    crate::facts::draw_model::EndEndpoint::Holder(h) => h.id() == s.place,
                                    _ => !end.holders.is_empty(),
                                })) {
                            format!("The borrow checker ties this loan to {who}'s lifetime even if execution skips the store.")
                        } else { format!("The borrow checker includes this loan among the possible sources of {who}.") };
                    let (text, mut meta) = apply_cond(reason, StmtKind::Plain);
                    for h in &end.holders {
                        tag(&mut meta,end,P::Held,h.place.id().local,&h.place.name);
                    }
                    entry.add_line_meta(text, None, meta);
                } else if end.holders.is_empty() && !end.reserved_only {
                    // (A loan a call took, `b.len()`: that call's, D52's
                    // construct for a desugared one.)
                    let call = vd.state_table.loan(body.function, end.loan).and_then(|i| i.to_call.as_ref().map(|c| c.trim_end_matches("()").to_owned()))
                        .or_else(|| loan_call(body, end.loan)).filter(|c| !c.starts_with("closure "));
                    if let Some(call) = call {
                        let took = protocol_construct(body, end.loan).map_or_else(|| styled_name_html(&call), |c| with_code_spans(&c));
                        let (text, mut meta) = apply_cond(format!("This was the borrow {took} took."), StmtKind::Plain);
                        if let Some(p) = lender.place() { tag(&mut meta,end,P::End,p.local,&target); }
                        entry.add_line_meta(text, None, meta);
                    }
                }
            }
            // (Lent again where this path joins one that still carries
            // it: free only until that join, said where it is.)
            if !end.rejoins.is_empty() {
                let (text, meta) = apply_cond(format!("This borrow stops restricting {target} only until the paths join."), StmtKind::Plain);
                entry.add_line_meta(text, None, meta);
                if end.rejoins.iter().any(|r| r.row == *row) {
                    let here = end.rejoins.iter().any(|r| r.row == *row && r.branch.is_some());
                    if let Some(text) = rejoin_restriction(end, rap.name(), here) { entry.add_line(text, None); }
                }
            }
        }
    }
    // Effects of values without columns, anchored to the proven source
    // place on the model's live leg. A closure-body mark explicitly
    // describes its capture, never the outer binding (D8).
}

/// Stage 2d: attaches teaching write/capture/guard notes, indirect writes,
/// owner writes, lent-column release notes, and projected-field drop/copy notes to `cs.at`.
fn attach_column_writes_and_owner_notes(
    cc: &ColCtx<'_>,
    vd: &VisualizationData,
    body_cols: &BodyColumns<'_>,
    layout_cols: &BodyColumns<'_>,
    _ctx: &Ctx<'_>,
    cs: &mut ColState<'_>,
) {
    let body = cc.body;
    let place = cc.place;
    let rap = cc.rap;
    let at = &mut cs.at;
    let mut extra = Vec::new();
    for (name, row, how, written) in &body.teaching.writes {
        if name != rap.name() { continue; }
        let n = styled_name_html(name);
        let text = match how {
            crate::facts::teaching::CaptureWrite::Value =>
                format!("The closure writes to its captured {n} here"),
            crate::facts::teaching::CaptureWrite::Reference =>
                format!("This assignment in the closure body writes through the closure's captured reference to {n}"),
            crate::facts::teaching::CaptureWrite::ThroughValue =>
                format!("This assignment writes to the value reached through the closure's captured {n}. The capture itself is not reassigned"),
            // (clfix1 class 4: `*h.r += 1` with h captured by reference
            // writes what h.r points to, through it; h is unchanged.)
            crate::facts::teaching::CaptureWrite::ThroughCapturedReference => match written.strip_prefix('*').filter(|r| !r.is_empty()) {
                Some(reference) => format!("The closure writes to {} (what {} points to) through its captured reference to {n}. It doesn't reassign {n}",
                    styled_name_html(written), styled_name_html(reference)),
                None => format!("The closure writes through a reference stored in {n}. It doesn't reassign {n}"),
            },
        };
        extra.push((*row, "closure_write", text, "teaching:closure_write", Vec::new(), None));
    }
    // (clos1: what an inline closure's code does to this captured
    // variable, on the row it is written on.)
    for (index, mark) in body.capture_marks.iter().enumerate().filter(|(_,m)| m.source == *rap.name()) {
        let capture=(crate::text_oracle::v2::enabled() && !mark.local && mark.closure.is_some() && !mark.occurrences.is_empty()).then_some(index);
        extra.push((mark.row, mark.event, mark.text.clone(), if mark.event == "closure_param" { "closure_body:param" } else { "closure_body:capture" }, mark.tokens.clone(),capture));
    }
    for (name, row, how) in &body.teaching.guards {
        if name != rap.name() { continue; }
        use crate::facts::teaching::GuardEffect;
        let n = styled_name_html(name);
        let (event, text) = match how {
            GuardEffect::Write => ("guard_write", format!("This assignment writes through the RefMut guard's mutable reference. It doesn't reassign {n}")),
            GuardEffect::Drop => ("temporary_drop", format!("The temporary RefMut guard is dropped here, releasing its runtime mutable borrow obtained through {n}")),
            GuardEffect::ConditionalDrop => ("temporary_drop", format!("If initialized on this path, the temporary RefMut guard is dropped here, releasing its runtime mutable borrow obtained through {n}")),
        };
        extra.push((*row, event, text, "teaching:refmut_guard", Vec::new(), None));
    }
    for (row, event, text, origin, tokens, capture) in extra {
        let leg = place.live.get(&row).map(|live| cc.lane_at(&live.leg, row)).or_else(|| {
            let mut keys = at.keys().filter(|(_, r)| *r == row);
            let (leg, _) = keys.next()?;
            keys.next().is_none().then(|| leg.clone())
        });
        // (clos1: a closure's code acts on the closure's own captured
        // value, which runs where the closure is called: it is drawn on
        // the column where the code is written even where the column's
        // own line doesn't reach, its value having been moved into the
        // closure, on the column's main lane.)
        let in_closure_body = matches!(origin, "closure_body:capture" | "closure_body:param" | "teaching:closure_write");
        let leg = leg.or_else(|| in_closure_body.then(Leg::default));
        let Some(leg) = leg else { continue };
        let entry = at.entry((leg, row)).or_default();
        // (A clause the facts have no effect of this place for: its
        // source is named, no site is borrowed from the dot.)
        entry.identity.origin(origin);
        if let Some(i)=capture {entry.identity.v2_captures.insert(i);}
        if !entry.events.contains(&event) { entry.events.push(event); }
        entry.add_line_meta(text, None, LineMeta { tokens, ..LineMeta::default() });
    }
    // Every MIR reference store gets its own clause, including Copy
    // stores and compound updates whose only old mark was a read.
    for (write, leg) in body.writes.iter().filter(|(w, _)|
        w.column == *rap.name() && place.locals.contains(&w.local)) {
        // Use the model's path at the exact store occurrence. Its leg
        // may have been canonicalized differently from the source arm.
        let mut sites: BTreeSet<_> = place.boundaries.iter().filter(|b| b.at == Some(write.site.at))
            .map(|b| (&b.leg, b.row)).collect();
        let exact: Vec<&ModelBoundary> = place.boundaries.iter().filter(|b| b.at == Some(write.site.at)).collect();
        if sites.is_empty() { sites.insert((&leg, write.site.row)); }
        for (leg, row) in sites {
            let drawn = cc.lane_at(leg, row);
            let conditional = leg_arms(leg).iter().any(|(branch, _)| !body.loop_heads.contains_key(branch));
            let entry = at.entry((drawn, row)).or_default();
            entry.at.insert(write.site.at);
            entry.projected_access = true;
            // (The store's own boundaries' sites; with none, the clause's
            // source is named.)
            let own: Vec<&&ModelBoundary> = exact.iter().filter(|b| b.leg == *leg && b.row == row).collect();
            if own.is_empty() { entry.identity.origin("reference_store"); }
            for b in own { for s in &b.sites { entry.identity.site(*s); } }
            let text = if let Some(result) = write.referent.as_ref().filter(|_| write.update && !conditional &&
                body.item_constructors.get(&write.local).is_some_and(|a|body.flow.result_iter.contains(a))) {
                format!("The Ok payload of {} is modified through {} (at {})", styled_name_html(result),
                    styled_name_html(&write.reference), styled_name_html(&write.place))
            } else {crate::svg_generator::hover_messages::event_dot_reference_store(write, conditional)};
            let mut meta = if write.update && write.place == format!("*{}", write.reference)
                && write.passed_as.is_none() && !write.caller_referent && !write.drops_old {
                LineMeta::kind(StmtKind::WriteThroughRef { holder: write.reference.clone(), lead: if conditional { "When this assignment runs, ".to_owned() } else { String::new() }, tail: format!(" is modified through {} (at {})", styled_name_html(&write.reference), styled_name_html(&write.place)), })
            } else { LineMeta::default() };
            if !entry.events.contains(&"write_through_ref") { entry.events.push("write_through_ref"); }
            if let Some(reg) = &body.claims {
                meta.tokens.push(reg.flow(&body.model,FlowClaim::WrittenThrough { place:write.local.index(),
                    through:Some(write.local.index()),indexed:false },write.local,[write.site.at],
                    styled_name_html(&write.reference),leg));
            }
            entry.add_line_meta(text, Some({ let (x, y) = body.model.exec_key(write.site.at); (x, y, 0) }), meta);
        }
    }
    let mut neutral_marks: BTreeSet<(Leg, usize)> = BTreeSet::new();
    // WRITE.R2: a store through another column's reference into data
    // this column lent it (`*e += 1` with e from `self.items.iter_mut()`).
    // The write lands in what the writing reference's own mutable
    // loans borrow (not what those places hold in turn: `*w = &d`
    // changes o, not what o points to); with several, it lands here
    // only when the reference points here.
    for (write, _) in body.writes.iter().filter(|(w, _)| w.column != *rap.name()) {
        let row = write.site.row;
        // (The loans the writing reference holds as the row begins: its
        // last use can be this write, so nothing after the row.)
        // (What this column lends as the row begins, too: the write can be
        // the reference's last use, which ends the loan on this row.)
        let Some(own) = body.model.sites.places[place.place_ix.0 as usize].typed.iter().find_map(|p| vd.state_table.cell(body.function, p, row, 0)) else { continue };
        let lent_before = vd.state_table.cell(body.function, &own.place, row.saturating_sub(1), 0);
        let held: BTreeSet<usize> = vd.state_table.cell(body.function, &PlaceId::local(write.local), row.saturating_sub(1), 0)
            .map(|c| c.holds.iter().copied().collect()).unwrap_or_default();
        let exclusive: Vec<&crate::facts::LoanInfo> = held.iter().filter_map(|&id| vd.state_table.loan(body.function, id))
            .filter(|info| matches!(info.source, LoanSource::Borrow | LoanSource::Caller) && info.kind.is_exclusive()).collect();
        // (vfix5, NC4: a store through a reference stored in the
        // borrowed place, `**r += 1` with `r` from `slot.as_mut()`,
        // changes what that stored reference points to, not the place
        // that stores it: a loan of a place that, as the row begins,
        // holds another of the writer's loans (`slot` holds `&mut a`),
        // or that the writer holds directly (`rr = &mut rx; **rr = 5`),
        // is passed through, not written.)
        // (vfix6: the places those passed-through loans borrow store the
        // reference the write goes through, `refs` for `**w += 10` with
        // `w` from `refs.iter_mut()`.)
        let mut stored_in: BTreeSet<String> = BTreeSet::new();
        let exclusive: Vec<&crate::facts::LoanInfo> = if write.through_stored_reference {
            let lender_root = |info: &crate::facts::LoanInfo| info.part_of.first().and_then(|p| body.model.place_model(p)).map(|p| p.name.clone()).or_else(|| shown(&info.lender));
            // (vfix6: or a place another of those loans names as its
            // direct holder, `arr` for `[&mut e, &mut g]`, whose state
            // cell lists no holds.)
            let passed = |info: &crate::facts::LoanInfo| body.model.sites.places[place.place_ix.0 as usize].typed.iter()
                .any(|p| p.local == write.local && info.direct_holders.contains(p)) || info.columns.iter().any(|p|
                vd.state_table.cell(body.function, p, row.saturating_sub(1), 0)
                    .is_some_and(|cell| exclusive.iter().any(|m| m.loan != info.loan && cell.holds.contains(&m.loan)))
                || exclusive.iter().any(|m| m.loan != info.loan && m.direct_holders.iter().any(|h| Some(h.local) == info.lender_local)));
            let (passed, written): (Vec<_>, Vec<_>) = exclusive.iter().copied().partition(|info| passed(info));
            stored_in = passed.into_iter().filter_map(lender_root).collect();
            written
        } else { exclusive };
        // (Where the value flow resolves the written place to a named
        // place, the write lands there alone: `alias = &mut item;
        // *alias = …` changes item, never what item's loans borrow,
        // which alias's type also carries, cn2.)
        if !rap.is_ref() && write.referent.as_deref().is_some_and(|target| !target.starts_with(['*', '(']) && !target.contains("[_]")
            && contract::root_of(target) != contract::root_of(rap.name())) { continue; }
        // (Likewise a store the value flow resolves to the caller's value
        // a repointed parameter or nested incoming reference slot was passed:
        // it lands there, never in what another column points to now, whatever
        // loans their shared lifetime makes the writer hold, cx-rv3-lfC W1 /
        // txfix11 C041.)
        if write.passed_as.is_some() || write.caller_nested_ref { continue; }
        let Some(mine) = exclusive.iter().find(|info| own.lent.iter().chain(lent_before.iter().flat_map(|c| &c.lent))
            .any(|l| l.loan == info.loan)) else { continue };
        // (A loan of data reached through a reference, `&mut *h.r`: the
        // write lands in that reference's referent, which this column
        // doesn't own; only a reference column says what it points to.)
        if mine.through.is_some() && !rap.is_ref() { continue; }
        let lender_of = |info: &crate::facts::LoanInfo| {
            let p = info.part_of.iter().find(|p| body.model.place_model(p).is_some()).cloned()
                .or_else(|| info.lender_place.as_ref().and_then(|p| body.model.column_id(p)).cloned())
                .or_else(|| info.lender_local.map(PlaceId::local))?;
            Some((p.clone(), body.model.place_model(&p)?.name.clone()))
        };
        let lenders: BTreeMap<PlaceId, String> = exclusive.iter().filter_map(|info| lender_of(info)).collect();
        if !body.model.sites.places[place.place_ix.0 as usize].typed.iter().any(|p| lenders.contains_key(p)) { continue; }
        // (A reborrow made through another of these loans, `&mut *r`
        // with `r = &mut s`, borrows the same data: one possible place
        // per chain of loans, named by its first lender.)
        let roots: BTreeMap<PlaceId, String> = exclusive.iter()
            .filter(|info| !info.made_through.iter().any(|parent| exclusive.iter().any(|o| o.loan == *parent)))
            .filter_map(|info| lender_of(info)).collect();
        let lenders = if roots.len() > 1 { roots } else { BTreeMap::from([(own.place.clone(), rap.name().clone())]) };
        let Some(lane) = place.live.get(&row).map(|live| cc.lane_at(&live.leg, row)) else { continue };
        // (A dot of its own that changes nothing of this place's state:
        // the place's stroke runs on through it.)
        if !at.contains_key(&(lane.clone(), row)) { neutral_marks.insert((lane.clone(), row)); }
        let n = styled_name_html(rap.name());
        let reference = write.column.clone();
        let r = styled_name_html(&reference);
        let label = mine.reference_label.clone().unwrap_or_else(|| mine.lender.clone());
        let holds_value = if rap.is_ref() { rap.points_to_copy() } else { rap.holds_value() };
        // (An assignment, `*x = v`, says what it does to the old value.)
        let place_html = styled_name_html(&write.place);
        // (The lender's own value isn't replaced: what changes is the
        // place the reference reaches, so the sentence's subject is
        // that place, never the lender column.)
        let assignment = if write.drops_old { format!("{place_html} is assigned a new value through {r}; the old value at {place_html} is dropped first") }
            else { format!("{place_html} is assigned a new value through {r}") };
        let what = if rap.is_ref() { format!("the {} {n} points to", if holds_value { "value" } else { "resource" }) }
            else { format!("{n}'s {}", if holds_value { "value" } else { "resource" }) };
        // A signature can retain the loan even when a custom iterator
        // manufactured the item. A reborrow also survives repointing
        // the reference it came through. Only name the actual writer.
        // If a reference was reassigned, its current target need not
        // be the object reached by an earlier reborrow. The writer's
        // own projection remains precise on every incoming path.
        let stale_candidates = lenders.len()>1 && !write.through_stored_reference
            && (body.flow.defs(write.local).nth(1).is_some()
                || lenders.keys().any(|p| body.flow.defs(p.local).nth(1).is_some()));
        let writer_only=stale_candidates || lenders.len()==1 && (body.item_constructors.get(&write.local).is_some_and(|a|body.flow.local_iter.contains(a))
            || body.flow.derived_through_opaque_call(write.local)
            || body.flow.repointed(&body.model,write.local,own.place.local,write.site.at));
        let target = write.target_local.filter(|l| write.update && !write.through_stored_reference && write.whole_referent
            && lenders.len() > 1 && lenders.contains_key(&PlaceId::local(*l)));
        if target.is_some_and(|l| own.place != PlaceId::local(l)) { continue; }
        let text = if target.is_some() {
            format!("{r} points to {n}. This write through {r} updates {n}")
        } else if writer_only {
            if write.update {format!("The value at {place_html} is modified through {r}")}else{assignment}
        } else if lenders.len() > 1 {
            if rap.is_ref() && label == *rap.name() { continue; }
            let mut alts: Vec<(String, bool, bool)> = lenders.iter().map(|(p, l)| {
                let other = body_cols.column_for_place(body.function.body, p);
                (l.clone(), other.is_some_and(|r| r.is_ref()), other.is_some_and(|r| if r.is_ref() { r.points_to_copy() } else { r.holds_value() }))
            }).collect();
            // Wording order is alphabetical; identity remains the
            // compiler place used above to select each column.
            alts.sort();
            // (vfix6: through a stored reference, it is that reference,
            // not the writer, that points into one of them: `w` points
            // into refs, whose element points into e or g.)
            let via = write.through_stored_reference.then(|| match stored_in.iter().collect::<Vec<_>>().as_slice() {
                [container] => format!("a reference stored in {}", styled_name_html(container)),
                _ => format!("a reference {r} reaches"),
            });
            if write.update {
                crate::svg_generator::hover_messages::event_dot_write_element_one_of(rap.name(), &reference, rap.is_ref(), holds_value, &reference, &alts, via.as_deref())
            } else {
                crate::svg_generator::hover_messages::event_dot_write_one_of(assignment, rap.name(), rap.is_ref(), holds_value, &reference, &alts, via.as_deref())
            }
        } else if !write.update && !(rap.is_ref() && label == *rap.name()) {
            if write.drops_old {
                format!("{assignment}; this writes to {what}")
            } else {
                format!("Assigning to {place_html} through {r} writes to {what}")
            }
        } else if rap.is_ref() && label == *rap.name() {
            // (The reference slot itself: `*z = &c` with `z = &mut y`.)
            if write.update { format!("{n} is modified through {r}") } else { format!("The reference in {n} is replaced through {r}") }
        } else if rap.is_ref() {
            crate::svg_generator::hover_messages::event_dot_write_through_deref(rap.name(), &reference, holds_value)
        } else {
            format!("{n}'s {} is modified through {r}", if holds_value { "value" } else { "resource" })
        };
        let entry = at.entry((lane, row)).or_default();
        entry.identity.origin("lender_write");
        if !entry.events.contains(&"write_through_ref") { entry.events.push("write_through_ref"); }
        let mut meta = LineMeta::default();
        if let Some(reg) = body.claims.as_ref().filter(|_| lenders.len()==1) {
            let local=if writer_only {write.local}else{own.place.local};
            meta.tokens.push(reg.flow(&body.model,FlowClaim::WrittenThrough { place:local.index(),
                through:Some(write.local.index()),indexed:false },local,[write.site.at],if writer_only {r}else{n},&Leg::default()));
        }
        entry.add_line_meta(text, Some({ let (x, y) = body.model.exec_key(write.site.at); (x, y, 0) }),meta);
    }
    // A store through a reference no variable holds (a call's result,
    // `*v.get_mut(0).unwrap() = ..`, `v[0] = ..`) into what this column
    // owns: the place as written, and whether the old value there is
    // dropped (`OwnerWrite`).
    for write in body.model.owner_writes.iter().filter(|w| w.columns.iter().any(|c| c == rap.name())) {
        let Some(lane) = place.live.get(&write.row).map(|live| cc.lane_at(&live.leg, write.row)) else { continue };
        let written = styled_name_html(&write.place);
        let text = if write.update && place.locals.iter().any(|l|body.flow.guards.contains(l)) && body.flow.indirect_store(write.at) {
            format!("The borrowed value is modified through {written}")
        } else if write.update && write.through_stored_ref {
            // (agg1: `*slots[0] += 1` changes what the reference stored
            // in slots[0] points to; slots's own value is only read.)
            let kind = if write.resource { "resource" } else { "value" };
            match write.place.strip_prefix('*') {
                Some(referent) => format!("The {kind} {} points to is modified through {written}", styled_name_html(referent)),
                None => format!("{written} is modified through a reference stored in {}", styled_name_html(rap.name())),
            }
        } else if write.update && rap.is_ref() {
            // (A reference column never owns: `v[0] += k` with `v: &mut
            // Vec<i32>` changes the resource v points to.)
            format!("The {} {} points to is modified through {written}",
                if rap.points_to_copy() { "value" } else { "resource" }, styled_name_html(rap.name()))
        } else if write.update {
            format!("{}'s {} is modified through {written}", styled_name_html(rap.name()),
                if rap.holds_value() { "value" } else { "resource" })
        } else if write.drops_old {
            // (tr2: the replacement named as written, where it has a name.)
            match &write.value {
                Some(value) => format!("The old value at {written} is dropped and {} is stored there", value_words(value)),
                None => format!("The old value at {written} is dropped and the replacement is stored there"),
            }
        } else {
            match &write.value {
                Some(value) => format!("{written} is assigned {}", value_words(value)),
                None => format!("{written} is assigned a new value"),
            }
        };
        let text = if write.indexed { format!("{text}, only if indexing succeeds") } else { text };
        let entry = at.entry((lane, write.row)).or_default();
        entry.identity.origin("lender_write");
        if !entry.events.contains(&"write_through_ref") { entry.events.push("write_through_ref"); }
        let mut meta = LineMeta::default();
        if let (Some(reg),Some(local)) = (&body.claims,place.locals.first().filter(|_|place.locals.len()==1)) {
            meta.tokens.push(reg.flow(&body.model,FlowClaim::WrittenThrough { place:local.index(),
                through:None,indexed:write.indexed },*local,[write.at],styled_name_html(rap.name()),&Leg::default()));
        }
        entry.add_line_meta(text, Some({ let (x, y) = body.model.exec_key(write.at); (x, y, 0) }),meta);
    }
    // D42: a part that a call or macro borrows along with its parent and
    // gives back on one row (`c.get()` lends `c`, and so `c.n`) gets its
    // own mark there, as rv3 drew it, from the loan's facts: the part is
    // wholly covered by the borrow, which is issued on the row and ends
    // on it, on a lane the place holds a value on.
    for (index, end) in body.model.ends.iter().enumerate().filter(|(_, e)| !e.hold_end && e.lent_columns.contains(rap.name())) {
        let Some(loan) = vd.state_table.loan(body.function, end.loan) else { continue };
        if loan.lender == *rap.name() || !registered_places(vd, body.function.body, rap).iter().any(|p| loan.whole.contains(p)) || loan.line != end.row { continue; }
        let Some(to) = loan.to_call.as_deref().or(loan.in_macro.as_deref()) else { continue };
        let lane = cc.lane_at(&end.leg, end.row);
        if at.get(&(lane.clone(), end.row)).is_some_and(|e| !e.events.is_empty()) { continue; }
        if !place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.from <= end.row && end.row <= sp.to && has_value(&sp.state))) { continue; }
        let line = crate::svg_generator::hover_messages::event_dot_lent_with_parent(rap.name(), &loan.lender,
            to.trim_end_matches("()"), loan.kind != FactBorrowKind::Shared);
        let mut meta = LineMeta::default();
        if end.leg != lane && !end.leg.0.is_empty() {
            let labels = leg_path_labels(body, &end.leg);
            if !labels.is_empty() {
                let joined = labels.join(" / ");
                meta.qualifiers.push(PathQualifier::arm(joined.clone(), joined));
                meta.leg_qualifier = true;
            }
        }
        let entry = at.entry((lane, end.row)).or_default();
        entry.identity.end(&body.model, index);
        if !entry.events.contains(&"lent_with_parent") { entry.events.push("lent_with_parent"); }
        let (x, y) = body.model.exec_key(end.occurrence.at);
        entry.add_line_meta(line, Some((x, y, 1)), meta);
    }
    // D42: a field whose parent is copied or moved whole into another
    // place with the same field drawn (`let q = p;` for `p.0`, `q.0`) is
    // copied or moved with it: its own mark, as rv3 drew it.
    for field in &body.model.sites.places[place.place_ix.0 as usize].typed {
        for (from, to, row, copy) in whole_part_transfers(body, &layout_cols, field) {
            let lane = cc.lane_at(&Leg::default(), row);
            if at.get(&(lane.clone(), row)).is_some_and(|e| !e.events.is_empty()) { continue; }
            if !place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.from <= row && row <= sp.to && has_value(&sp.state))) { continue; }
            let entry = at.entry((lane, row)).or_default();
            entry.identity.origin("part_of_whole_transfer");
            entry.events.push(if copy { "duplicate" } else { "move" });
            let (what, how) = if copy { ("value", "copied") } else { ("resource", "moved") };
            let from_word = body.model.place_wording(&from).unwrap_or("");
            let to_word = body.model.place_wording(&to).unwrap_or("");
            let mut meta = LineMeta::default();
            if let Some(reg) = &body.claims {
                let dest=Some(to.local.index());
                let pred=if copy {FlowClaim::Copied{from:from.clone(),to:dest,callee:None}}
                    else {FlowClaim::Moved{from:from.clone(),to:dest,part:true,callee:None}};
                let marks=body.model.arrow_records.iter().filter_map(|r|match &r.arrow {
                    Arrow::Move{to:dst,..}|Arrow::Copy{to:dst,..} if dst.place().is_some_and(|p|p.contains(&to)) => r.at,
                    _=>None,
                });
                meta.tokens.push(reg.flow(&body.model,pred,from.local,marks,styled_name_html(from_word),&Leg::default()));
            }
            let text=if copy && body.flow.defs(to.local).count()>1 && from.projection.len()==1
                && body.flow.alternative_copy(to.local,&from) {
                let binding = styled_name_html(body.model.place_wording(&PlaceId::local(to.local)).unwrap_or(""));
                format!("The pattern binding {binding} from {} would copy {} to {}", styled_name_html(from_word), styled_name_html(rap.name()), styled_name_html(to_word))
            } else {format!("{}'s {what} is {how} to {}, as part of {}", styled_name_html(rap.name()), styled_name_html(to_word), styled_name_html(from_word))};
            entry.add_line_meta(text, None,meta);
        }
    }
    // D42: an operand of a struct or tuple literal evaluated above its
    // store (`username: String::from(..),` in `let user1 = User { .. };`,
    // `FieldPrep`): the field's mark on that row says what is prepared
    // for it, and a stroke in the no-value style runs to the store,
    // where the field gets the value (its dot there says so).
    // (A constant operand, `active: true`, too, as rv3 drew it (D42,
    // lfG2): what is prepared is the constant; the field gets it at the
    // store, whose dot says so.)
    cs.neutral_marks = neutral_marks;
}

/// Stage 2e: collects construction preparation strokes, staged fork notes, and
/// folding exit marks for the column.
fn attach_column_constructions_forks_and_folds(
    cc: &ColCtx<'_>,
    vd: &VisualizationData,
    ctx: &Ctx<'_>,
    cs: &mut ColState<'_>,
    exit_folds: &mut Vec<ExitFold>,
) {
    let body = cc.body;
    let place = cc.place;
    let rap = cc.rap;
    let plan = cc.plan;
    let forked = &cc.forked;
    let census = cc.census;
    let body_ix = cc.body_ix;
    let at = &mut cs.at;
    let mut prep_strokes: Vec<(Leg, usize, usize, String)> = Vec::new();
    for c in body.model.constructions.iter().filter(|c| place.locals.contains(&c.local)) {
        for prep in c.prepared.iter().filter(|p| p.column == *rap.name()) {
            let Some(store) = place.boundaries.iter().find(|b| b.at == Some(c.at) && b.effects.contains(&Fx::Init)) else { continue };
            if prep.row >= store.row { continue; }
            // (bkfix 12: the whole phrase styled, "field `active` of
            // `user1`", never the struct's name bare.)
            let dest = prep.destination.to_html();
            let text = match &prep.part {
                crate::facts::draw_model::transfers::Part::Returned { callee, .. } =>
                    format!("The value being prepared for {dest} receives the value returned by {}", callee.to_html()),
                crate::facts::draw_model::transfers::Part::Unknown => format!("The value being prepared for {dest} is computed here"),
                crate::facts::draw_model::transfers::Part::Constant(value) => format!("The initializer for {dest} uses the constant {}", styled_name_html(value)),
                _ => continue,
            };
            let lane = cc.lane_at(&store.leg, prep.row);
            let entry = at.entry((lane.clone(), prep.row)).or_default();
            entry.identity.origin("field_prep");
            if !entry.events.contains(&"field_prepared") { entry.events.push("field_prepared"); }
            entry.add_line(text, None);
            let title = format!("{} has no value yet: the value being prepared for it is held until {} gets its value at L{}",
                styled_name_html(rap.name()), styled_name_html(&c.column), crate::row_space::shown_line(store.row));
            prep_strokes.push((lane, prep.row, store.row, title));
        }
    }
    // lfF: a staged value's mark (a `break` value, an arm's or a block's
    // value stored before its `let` finishes, S2) that no stroke of its
    // lane leaves runs to where its `let` finishes in the no-value style,
    // as a field's prepared value does: its line reaches the landing
    // mark on the same lane, never a dot floating above it.
    for b in place.boundaries.iter() {
        let Some(sb) = b.staged else { continue };
        if sb.row <= b.row { continue; }
        let lane = mark_lane(plan, b);
        if !at.get(&(lane.clone(), b.row)).is_some_and(|e| e.events.contains(&"staged_init")) || !at.contains_key(&(lane.clone(), sb.row)) { continue; }
        if place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.from < sb.row && sp.to > b.row)) { continue; }
        if prep_strokes.iter().any(|(l, from, _, _)| *l == lane && *from == b.row) { continue; }
        let component = body.model.sites.places[place.place_ix.0 as usize].typed.iter().any(|p| !p.projection.is_empty());
        let title = crate::svg_generator::hover_messages::staged_binding_held(rap.name(), staged_pattern(body, sb), sb.init, sb.row, component);
        prep_strokes.push((lane, b.row, sb.row, title));
    }
    // D59 (lanerev §4 option A, m_11, c6_10): a branch whose arms
    // produce the value the place's `let` is initialized with (S2, the
    // plan's `deferred` rule) is forked where it switches, as rv3 drew
    // it: a mark there says the place doesn't exist yet, and a leg in
    // the no-value style (m_04's) runs from it into each arm, to the
    // arm's first mark, or, for an arm that never reaches the end of the
    // branch, to its stop bar (`staged_legs`, drawn with the stop bars).
    let mut staged_forks: Vec<(BranchId, Leg, usize, Option<String>, Vec<(Leg, bool)>)> = Vec::new();
    for key in forked.iter().filter(|key| cc.deferred(key)) {
        // (Its arms' staged values, S2: the `let` they are for.)
        let staged = place.boundaries.iter().filter(|b| leg_arms(&b.leg).iter().any(|(br, _)| br == *key)).find_map(|b| b.staged);
        let (Some(sb), Some(branch)) = (staged, plan.get(*key)) else { continue };
        let Some(fork) = branch.fork.filter(|&f| f < sb.row) else { continue };
        let parent = branch.lane.clone().unwrap_or_default();
        if at.contains_key(&(parent.clone(), fork)) { continue; }
        let arms: Vec<(Leg, bool)> = branch.arms.iter().map(|a| (arm_lane(&parent, key, a.index), a.leaves_branch())).collect();
        // (Only where every arm's lane starts below the switch.)
        if arms.iter().any(|(lane, _)| at.keys().any(|(l, r)| l == lane && *r <= fork)) { continue; }
        let entry = at.entry((parent.clone(), fork)).or_default();
        let fork_site = body.model.sites.find(place.place_ix, SiteOrigin::Control { branch: Some((*key).clone()), role: "fork", point: None },
            &crate::facts::draw_model::sites::Route { raw: Vec::new(), drawn: Leg::default() });
        match fork_site { Some(site) => entry.identity.site(site), None => entry.identity.origin("staged_fork") }
        if !entry.events.contains(&"branch") { entry.events.push("branch"); }
        let projected = &body.model.sites.places[place.place_ix.0 as usize].typed;
        let pattern = staged_pattern(body, sb);
        let when = if pattern.is_none() && matches!(projected.as_slice(), [p]
            if matches!(p.projection.as_slice(), [crate::facts::EndProjection::Field(_)])) {
            None
        } else if pattern.is_none() && projected.iter().any(|p| !p.projection.is_empty()) {
            Some(format!("{} holds its part after the branches join", styled_name_html(rap.name())))
        } else {
            Some(crate::svg_generator::hover_messages::staged_binding_when(rap.name(), pattern, sb.init))
        };
        let simple_branch = pattern.is_none() && projected.iter().all(|p| p.projection.is_empty())
            && matches!(sb.init, crate::facts::draw_model::LetInit::Branch);
        entry.add_line(crate::svg_generator::hover_messages::staged_fork(rap.name(), when.as_deref(), simple_branch), None);
        if entry.mark.is_none() { entry.mark = Some((false, (*key).clone())); }
        staged_forks.push(((*key).clone(), parent, fork, when, arms));
    }
    // The join of a branch whose arms give the place its value: where
    // the lanes meet, the place holds the value the arm that ran gave
    // it (the model has no join boundary for a place it doesn't divide).
    for key in forked.iter().filter(|key| !place.arm_forks.contains(&body.branches[**key].1) && cc.deferred(key)) {
        let Some(join) = body.branches[*key].1 else { continue };
        let leaves = plan.get(*key).and_then(|b| b.lane.clone()).unwrap_or_default();
        // (S2: a branch inside a staged `let` initializer joins the
        // arms' values, which the binding gets where its `let` finishes.)
        let line = match place.staged_branches.get(*key) {
            Some(sb) => crate::svg_generator::hover_messages::staged_binding_value(rap.name(), staged_pattern(body, *sb),
                binding_value(rap, vd.state_table.place_value_type(body.function, &body.model.sites.places[place.place_ix.0 as usize].typed).is_some_and(|t| t.copy)).0, sb.init, ctx.column_key().places.iter().any(|p| !p.projection.is_empty())),
            None => ctx.join_title(body.branch_hirs.get(*key).copied(), join, None),
        };
        let join_site = body.model.sites.find(place.place_ix, SiteOrigin::Control { branch: Some((*key).clone()), role: "join", point: None },
            &crate::facts::draw_model::sites::Route { raw: Vec::new(), drawn: Leg::default() });
        let entry = at.entry((leaves, join)).or_default();
        match join_site { Some(site) => entry.identity.site(site), None => entry.identity.origin("deferred_join") }
        if !entry.events.contains(&"branch_join") { entry.events.push("branch_join"); }
        entry.add_line_meta(line, None, ctx.join_meta(body.model.branch_joins.get(*key).copied()));
        if entry.mark.is_none() { entry.mark = Some((true, (*key).clone())); }
    }
    // R2, R3 (lfD): a mark that only states what an early `return`
    // makes true, on a row where none of the place's
    // drawn runs starts or ends (D29), is left out, and its statement
    // goes on the exit row's marks (`ExitFold`):
    // - R3: the exit's scope end of a place with nothing to drop, where
    //   the column goes on (a later mark): "returning ends the scope of
    //   …" is one clause on the return's own mark;
    // - R2: loan ends on the exit's way out that nothing after them can
    //   observe (`EndOccurrence::unblocked_exit`).
    // (Nor a mark that carries a transport of its column: its exact dot,
    // or the column's mark on the transport's row, D46's first home.)
    let run_bound = |row: usize| place.plan.lanes.values().any(|l| l.spans.iter().any(|sp| sp.from == row || sp.to == row));
    let carries = |e: &DotEntry, row: usize| body.model.transfers.iter().any(|t| t.column == *rap.name() && (t.row == row || e.at.contains(&t.at)));
    let last_row = at.keys().map(|(_, r)| *r).max();
    let folds: Vec<((Leg, usize), ExitFold)> = at.iter().filter(|((_, row), e)| !run_bound(*row) && !carries(e, *row)).filter_map(|((lane, row), e)| {
        let key = (lane.clone(), *row);
        let mut identity = e.identity.clone();
        for end in &e.stated_ends { for &local in &place.locals { identity.extend(&scope_end_identity(&body.model, local, end)); } }
        let fold = |cond: String, qual: Option<PathQualifier>, text: Option<String>, identity: MarkIdentity, ends: Vec<crate::facts::ScopeEnd>| ExitFold {
            body: body.function.body.index, row: *row, cond, qual, name: rap.name().clone(), text, identity, ends };
        let first_bare = e.metas.first().and_then(|m| m.bare_exit.as_deref());
        let scope_only = !e.drop && first_bare.is_some() && last_row.is_some_and(|last| last > *row)
            && e.events.iter().all(|ev| matches!(*ev, "exit_path_scope_end" | "owner_go_out_of_scope" | "ref_go_out_of_scope"))
            && !e.lines.is_empty() && e.metas.len() == e.lines.len()
            && e.metas.iter().all(|m| m.bare_exit.as_deref() == first_bare);
        if let (true, Some(cond)) = (scope_only, first_bare) {
            let qual = e.metas.first().and_then(|m| m.qualifiers.first()).cloned();
            return Some((key, fold(cond.to_owned(), qual, None, identity, e.stated_ends.clone())));
        }
        let ends_only = !e.drop && !e.ends.is_empty()
            && e.events.iter().all(|ev| matches!(*ev, "static_reacquire" | "mutable_reacquire" | "hold_end" | "conditional_release"))
            && !e.identity.effects.is_empty() && e.identity.effects.iter().all(|t| matches!(t.role, Fx::BorrowEnd | Fx::HoldEnd));
        if !ends_only { return None; }
        let exits: BTreeSet<Option<usize>> = e.ends.iter().map(|&i| body.model.ends[i].unblocked_exit).collect();
        let [Some(exit)] = exits.into_iter().collect::<Vec<_>>()[..] else { return None };
        // (The exit's written row: its departure's drawn row can be a
        // closing brace below it.)
        let x = body.model.exit_points.get(exit)?;
        let exit_row = x.written.0;
        if exit_row < *row { return None; }
        let cond = body.exit_cond_text(Exit::Return, exit_row);
        let qual = Some(PathQualifier::phrase(cond.clone(), cond.clone(), true));
        let text = exit_end_clause(body, &vd.state_table, rap.name(), &e.ends)?;
        Some((key, ExitFold { row: exit_row, ..fold(cond, qual, Some(text), identity, Vec::new()) }))
    }).collect();
    for (key, fold) in folds {
        if census {
            for t in fold.identity.effect_tokens() { eprintln!("RV3_ORIGIN\t{}\t{}\t{}\t{}\t{t}\tskipped:exit_fold\t{}", body.model.function, rap.name(), key.1, key.0, sites_token(body_ix, &fold.identity.sites)); }
        }
        at.remove(&key);
        exit_folds.push(fold);
    }
    // The registry (`SiteLayout`), filled before anything is painted:
    // every dot at its band port, under its mark and every site it
    // combines (a fork or join dot at its branch's port, any other on
    // its lane's column), and each dividing branch's control sites at
    // their ports.
    // (A dot stands for the whole instruction it states: its sites and
    // the input, effect and output phases joined to them by `Within`
    // edges, and the observations `Derived` from them.)
    // (Built once per body: the edges are the body's, not the place's.)
    cs.prep_strokes = prep_strokes;
    cs.staged_forks = staged_forks;
}

/// Stage 2f: computes per-body site phase-closure maps and registers every dot
/// and fork/join anchor into `anchors` and `site_dots`.
fn register_column_site_anchors(
    cc: &ColCtx<'_>,
    cs: &ColState<'_>,
    anchors: &mut SiteLayout,
    phase_maps: &mut BTreeMap<u32, (BTreeMap<SiteId, Vec<SiteId>>, BTreeMap<SiteId, Vec<SiteId>>)>,
    site_dots: &mut SiteDots,
    display: &BTreeMap<ModelRow, SvgRow>,
) {
    let hash = cc.hash;
    let body = cc.body;
    let place = cc.place;
    let plan = cc.plan;
    let body_ix = cc.body_ix;
    let at = &cs.at;
    let y_of = |line: usize| display.get(&ModelRow(line)).map(|&SvgRow(row)| (row, get_y_axis_pos(row)));
    let (phases, within) = &*phase_maps.entry(body_ix).or_insert_with(|| {
        let mut phases: BTreeMap<SiteId, Vec<SiteId>> = BTreeMap::new();
        let mut within: BTreeMap<SiteId, Vec<SiteId>> = BTreeMap::new();
        for e in body.model.sites.edges.iter().filter(|e| matches!(e.role, FlowRole::Within | FlowRole::Derived)) {
            phases.entry(e.from).or_default().push(e.to);
            phases.entry(e.to).or_default().push(e.from);
            if e.role == FlowRole::Within {
                within.entry(e.from).or_default().push(e.to);
                within.entry(e.to).or_default().push(e.from);
            }
        }
        (phases, within)
    });
    let closure = |seed: &[SiteId], edges: &BTreeMap<SiteId, Vec<SiteId>>| -> Vec<SiteId> {
        let mut sites = seed.to_vec();
        let mut i = 0;
        while i < sites.len() {
            for s in edges.get(&sites[i]).into_iter().flatten() { if !sites.contains(s) { sites.push(*s); } }
            i += 1;
        }
        sites
    };
    // (Task E: the place's site of each fact effect a dot states, a
    // loan end merged into the holder's dot among them: an arrow drawing
    // that effect ends at that dot.)
    let mut effect_sites: BTreeMap<EffectId, Vec<SiteId>> = BTreeMap::new();
    for site in body.model.sites.of_place(place.place_ix) {
        if let SiteOrigin::Effect { effect, .. } = site.origin {
            effect_sites.entry(body.model.effect_ids[effect.0 as usize].0.clone()).or_default().push(site.id);
        }
    }
    for ((lane, row), entry) in at {
        let Some((_, row_y)) = y_of(*row) else { continue };
        let y = anchors.dot_port(lane, row_y, &entry.mark);
        // A group's range comparisons take place before the binding.
        // On a centered arm the group and the committed copy can have
        // exactly the same port. Keep the tests on the approach.
        let y = if crate::text_oracle::v2::enabled() && entry.events == ["duplicate"]
            && entry.at.len() > 1 && entry.at.iter().all(|a| !body.model.committed_arms.contains_key(a))
            && at.iter().any(|((arm, line), copy)| {
                let Some(&(key, i)) = arm.0.last() else { return false };
                *line == *row && copy.events == ["duplicate"] && copy.at.len() == 1
                    && copy.at.iter().any(|a| body.model.committed_arms.get(a) == Some(&(key, i)))
                    && body.match_branches.contains(&key) && arm_lane(lane, &key, i) == *arm
                    && anchors.x_of(lane) == anchors.x_of(arm) && anchors.dot_port(arm, row_y, &copy.mark) == y
                    && place.plan.lanes.get(arm).is_some_and(|l| l.spans.iter().any(|s|
                        !s.jump && s.from < *row && *row <= s.to && has_value(&s.state)))
            })
        {
            y - 13
        } else { y };
        let sites = closure(&entry.identity.sites, phases);
        anchors.register(lane, *row, y, &sites);
        let x = cc.dot_x(anchors, lane, &entry.mark) as i64;
        let column = site_dots.entry((body.function.body.index, DotColumn(place.place_ix, hash))).or_default();
        let stated = entry.identity.effects.iter().filter_map(|t| effect_sites.get(t)).flatten();
        for (s, tier) in closure(&entry.identity.sites, within).iter().map(|s| (s, 0)).chain(sites.iter().map(|s| (s, 1))).chain(stated.map(|s| (s, 2))) {
            let at = column.entry(*s).or_default();
            if !at.iter().any(|p| (p.0, p.1) == (x, y) && p.3 <= tier) { at.push((x, y, row_y, tier)); }
        }
    }
    for (key, branch) in plan.iter().filter(|(_, b)| b.forks) {
        let lane = branch.lane.clone().unwrap_or_default();
        let route = crate::facts::draw_model::sites::Route { raw: Vec::new(), drawn: Leg::default() };
        for (role, port) in [("fork", anchors.fork.get(key).copied()), ("join", anchors.join.get(key).copied())] {
            let (Some(port), Some(site)) = (port, body.model.sites.find(place.place_ix, SiteOrigin::Control { branch: Some(key.clone()), role, point: None }, &route)) else { continue };
            anchors.sites.entry(site).or_insert((lane.clone(), port));
        }
    }
}

/// Stage 2g: computes the drawable mark rows, seam rows, and split `LaneSpan`
/// list for a single lane of a column.
fn prepare_lane_spans(
    cc: &ColCtx<'_>,
    vd: &VisualizationData,
    body_cols: &BodyColumns<'_>,
    cs: &mut ColState<'_>,
    anchors: &SiteLayout,
    lane: &Leg,
    lane_plan: &crate::facts::draw_model::PlaceLane,
) -> Option<PreparedLaneSpans> {
    let body = cc.body;
    let place = cc.place;
    let rap = cc.rap;
    let plan = cc.plan;
    let at = &cs.at;
    let cell_check = &mut cs.cell_check;
    let lane_of_cell = |leg: &Leg, row: usize| cc.lane_at(leg, row);
    let x = anchors.x_of(lane);
    let arm = lane_plan.arm.as_ref().and_then(|a| Some((a, plan.get(&a.branch)?)));
    let (fork, join) = arm.map_or((None, None), |(_, b)| (b.fork, b.join));
    let mut marks: BTreeSet<usize> = at.keys().filter(|(l, _)| l == lane).map(|(_, row)| *row).collect();
    marks.extend(fork);
    marks.extend(join);
    for (_, b) in dividing(plan, lane) {
        marks.extend(b.fork);
        marks.extend(b.join);
    }
    // A field's line starts where it gets its value, which its
    // struct's dot on that row states (`let user1 = User { … }`):
    // the field has no dot of its own there.
    if rap.name().contains('.') {
        let mut last_end = None;
        for span in &lane_plan.spans {
            if last_end != Some(span.from) { marks.insert(span.from); }
            last_end = Some(span.to);
        }
    }
    // A lane holding a value past its last mark (the dot of its
    // scope end sits on an arm the place isn't divided at, or has
    // nothing to say) runs to its last row.
    if let Some(end) = lane_plan.spans.iter().map(|s| s.to).max() {
        if !marks.is_empty() && marks.iter().all(|m| *m < end) { marks.insert(end); }
    }
    let (Some(&first), Some(&last)) = (marks.first(), marks.last()) else { return None };
    let parent = lane_plan.parent.clone().unwrap_or_default();
    let parent_x = anchors.x_of(&parent);
    let label = arm.and_then(|(a, _)| body.arm_labels.get(&a.branch)?.get(a.index).cloned());
    // (Strokes are also cut where an interval of a leg drawn on the
    // lane starts or ends, as each observation's stretch.)
    // (And at the join of a branch the lane's legs pass, where the
    // join cell is observed.)
    let seams: BTreeSet<usize> = place.legs.iter().flat_map(|(leg, ivs)| ivs.iter().flat_map(|iv| [iv.from, iv.to])
        .filter(move |&r| cc.lane_at(leg, r) == *lane))
        .chain(plan.values().filter_map(|b| b.join.filter(|&j| cc.lane_at(&b.parent, j) == *lane)))
        // (and where the place's live state on the lane changes, D11)
        .chain(place.live.iter().filter(|(r, live)| cc.lane_at(&live.leg, **r) == *lane
            && place.live.get(&(**r - 1)).is_some_and(|prev| prev.state != live.state)).map(|(r, _)| *r))
        // (and where the loans it states change, sk1)
        .chain(loan_seams(body, &vd.state_table, &body_cols, place, rap, lane))
        // (lfO, #1880: and where an undivided arm's `break` lands with
        // what it gave the place, `undivided_arm_cell`)
        .chain(plan.values().filter(|b| !b.divides()).flat_map(|b| b.arms.iter().map(move |a| (b, a)))
            .filter_map(|(b, a)| a.breaks_to.filter(|&to| cc.lane_at(&b.parent, to) == *lane
                && arm_gives(body, &vd.state_table, place, place_column(body, place), &b.parent, a))))
        .collect();
    // geoR (M2): the run-end contract, on what is painted. A stroke
    // ends at a mark of its lane (a dot, a fork or join port), or
    // goes on (another span from its row). A reference's stroke
    // that ends at no mark where the reference is dead on the lane
    // (its loan end said nowhere, D12) ends at its last use, the
    // lane's last mark before (D30.2: no stub past the last use).
    // Any other end at no mark is reported (`RV3_UNDRAWN_END`).
    let mut spans: Vec<crate::facts::draw_model::LaneSpan> = lane_plan.spans.clone();
    if spans.is_empty() && lane.is_empty() && first < last {
        if let Some(span) = unused_receipt(cc, first, last) {
            spans.push(span);
            return Some(PreparedLaneSpans {
                x, fork, join, marks, first, last, parent_x, label, seams: BTreeSet::new(), spans,
            });
        }
    }
    if let (Some((cut, exit, site)), [span]) = (unused_parameter(cc), spans.as_mut_slice()) {
        if lane.is_empty() && span.to == cut && last == exit {
            // Do this before trimming to the last use. There is no
            // use and the slot holds the input up to the return.
            span.to = exit;
            span.sites.to = Some(site);
            return Some(PreparedLaneSpans {
                x, fork, join, marks, first, last, parent_x, label, seams: BTreeSet::new(), spans,
            });
        }
    }
    // (bk1 W6: a struct or tuple every field of which was moved out
    // holds nothing usable and nothing to drop (`let (a, b) = pair;`,
    // E0382 on any use of `pair`; MIR never drops it): its line ends
    // at the move, as 2.x's `trunk_ends_at_fields` ends it (D15/D29:
    // a line ends where its value ends). Its scope end is still a
    // dot.)
    if matches!(rap, ResourceAccessPoint::Struct(s) if !s.is_box) {
        let emptied = |sp: &crate::facts::draw_model::LaneSpan| !sp.jump && sp.state.init == crate::facts::table::Init::Partly
            && stroke_cell(body, &vd.state_table, place, &sp.leg, sp.from, &sp.state, &lane_of_cell, Some(&sp.leg), false, false)
                .is_some_and(|obs| obs.cell.ok().is_some_and(|c| c.init == crate::facts::table::Init::Partly)
                    && obs.cell.ok().is_some_and(|cell| titles::trunk_ends_at_fields(&vd.state_table, body.function, &cell.place, &|p| obs.related(p))));
        if let Some(check) = cell_check.as_mut() {
            check.cx.undrawn.extend(spans.iter().filter(|sp| emptied(sp)).map(|sp| (lane.clone(), sp.from, sp.to, "fields_all_moved")));
        }
        spans.retain(|sp| !emptied(sp));
    }
    {
        let dead_at = |row: usize| place.observations.iter().any(|(l, ps)| cc.lane_at(l, row) == *lane
            && ps.iter().find(|o| o.row >= row).is_some_and(|o| o.row == row && o.state.as_ref().is_some_and(|s| s.reference_live == Some(false))));
        let mut i = 0;
        while i < spans.len() {
            let sp = spans[i].clone();
            let goes_on = spans.iter().any(|n| n.from == sp.to) || marks.contains(&sp.to);
            if !goes_on && !sp.jump && rap.is_ref() && sp.state.reference_live == Some(true) && dead_at(sp.to) {
                // (Back along the stroke: the spans that run into it.)
                let mut start = sp.from;
                while let Some(p) = spans.iter().find(|p| !p.jump && p.to == start && p.state == sp.state && !marks.contains(&start)) { start = p.from; }
                let cut = marks.range(start..sp.to).next_back().copied().unwrap_or(start);
                if std::env::var_os("RV3_UNDRAWN_END").is_some() {
                    eprintln!("RV3_UNDRAWN_END\t{}\t{}\t{lane}\t{}\ttrimmed_to_last_use:{cut}", body.model.function, rap.name(), sp.to);
                }
                for p in spans.iter_mut().filter(|p| !p.jump && p.state == sp.state && p.from >= start && p.to <= sp.to) {
                    if let Some(check) = cell_check.as_mut().filter(|_| p.to > cut) { check.cx.undrawn.push((lane.clone(), cut.max(p.from), p.to, "ref_trimmed_to_last_use")); }
                    p.to = p.to.min(cut); p.from = p.from.min(p.to);
                }
                spans.retain(|p| p.from < p.to);
                i = 0;
                continue;
            }
            i += 1;
        }
        if std::env::var_os("RV3_UNDRAWN_END").is_some() {
            // (An arm lane's stroke also meets its inactive stretch
            // where a sibling arm's rows begin or end.)
            let ports: BTreeSet<usize> = arm.map(|(_, b)| b.arms.iter().filter_map(|a| a.rows).flat_map(|(lo, hi)| [lo, hi]).collect()).unwrap_or_default();
            let marks: BTreeSet<usize> = marks.union(&ports).copied().collect();
            for sp in spans.iter().filter(|sp| !sp.jump && sp.from >= first && sp.to <= last) {
                if !marks.contains(&sp.to) && !spans.iter().any(|n| n.from == sp.to) {
                    eprintln!("RV3_UNDRAWN_END\t{}\t{}\t{lane}\t{}\tend\t{}", body.model.function, rap.name(), sp.to, sp.sites.rules.join(","));
                }
                if !marks.contains(&sp.from) && !spans.iter().any(|n| n.to == sp.from) {
                    eprintln!("RV3_UNDRAWN_END\t{}\t{}\t{lane}\t{}\tstart\t{}", body.model.function, rap.name(), sp.from, sp.sites.rules.join(","));
                }
            }
        }
    }
    let last = if crate::text_oracle::v2::enabled() {
        projected::release(cc, body_cols, &vd.state_table).map_or(last, |end| last.min(end))
    } else { last };
    Some(PreparedLaneSpans {
        x, fork, join, marks, first, last, parent_x, label, seams, spans,
    })
}

// The MIR visitor that computes unused_args excludes writes and
// address-taking as well as reads. Check for one unsplit slot.
fn unused_reference(cc: &ColCtx<'_>) -> bool {
    let place = cc.place;
    crate::text_oracle::v2::enabled() && cc.rap.is_ref()
        && place.plan.lanes.len() == 1 && !place.plan.branches.values().any(|b| b.forks)
        && place.locals.len() == 1
        && place.locals.first().is_some_and(|l| cc.body.model.unused_args.contains(l))
}

// When the incoming loan has no live interval at all the planner
// omits even the receipt. The parameter is still in the slot. Only
// connect its own two boundaries if every observation agrees on
// that state apart from loan liveness. Leave any exit note intact.
fn unused_receipt(cc: &ColCtx<'_>, first: usize, last: usize)
    -> Option<crate::facts::draw_model::LaneSpan>
{
    use crate::facts::draw_model::{LaneSpan, SpanSites};
    if !unused_reference(cc) { return None; }
    let mut start = None;
    let mut stop = None;
    for b in &cc.place.boundaries {
        if !b.last_uses.is_empty() || !b.ends.is_empty() { return None; }
        if b.effects.is_empty() { continue; }
        if !b.leg.is_empty() { return None; }
        let [site] = b.sites.as_slice() else { return None };
        match (b.effects.len(), b.effects.first()) {
            (1, Some(Fx::Init)) if start.is_none() && b.row == first => start = Some(*site),
            (1, Some(Fx::ScopeEnd)) if stop.is_none() && b.row == last => stop = Some(*site),
            _ => return None,
        }
    }
    let (from, to) = (start?, stop?);
    let leg = Leg::default();
    let state = cc.place.observations.get(&leg)?.first()?.state.as_ref()?;
    if state.init != crate::facts::table::Init::Own || state.reference_live != Some(true)
        || cc.place.observations.values().flatten().any(|o| {
            !o.state.as_ref().is_some_and(|s| s.reference_live.is_some()
                && Permission { reference_live: state.reference_live, ..s.clone() } == *state)
        })
    {
        return None;
    }
    Some(LaneSpan {
        from: first, to: last, state: state.clone(), arrival: Arrival::Boundary,
        pieces: vec![(first, leg.clone(), Some(from), Some(to))], leg, jump: false,
        sites: SpanSites { from: Some(from), to: Some(to), through: Vec::new(), rules: vec!["receipt"] },
        before_latch: None, row_sites: vec![(first, from)], cells: Vec::new(),
    })
}

// A liveness transition at the first instruction of an unused
// reference parameter is not a use. Use the one scope-end site for
// both the rail and its bracket.
fn unused_parameter(cc: &ColCtx<'_>) -> Option<(usize, usize, SiteId)> {
    use crate::facts::draw_model::Attachment;
    if !unused_reference(cc) { return None; }
    let place = cc.place;
    let [span] = place.plan.lanes.values().next()?.spans.as_slice() else { return None };
    if span.jump || !span.leg.is_empty() || span.state.reference_live != Some(true)
        || span.sites.rules.as_slice() != ["receipt"]
    {
        return None;
    }
    let mut scopes = place.boundaries.iter().filter(|b| b.effects.contains(&Fx::ScopeEnd));
    let scope = scopes.next()?;
    let [site] = scope.sites.as_slice() else { return None };
    if scopes.next().is_some() || scope.row <= span.to || !scope.leg.is_empty() {
        return None;
    }
    let mut last = false;
    for b in &place.boundaries {
        if !b.last_uses.is_empty() { return None; }
        // An early return can have a real, separate return note.
        // Leave it in place on this otherwise unsplit line.
        if b.structure == "fn_exit" && b.effects.is_empty() && b.ends.is_empty()
            && span.to < b.row && b.row < scope.row
        {
            continue;
        }
        if !b.leg.is_empty() { return None; }
        match (b.effects.len(), b.effects.first()) {
            (1, Some(Fx::Init)) if b.row == span.from => (),
            (1, Some(Fx::ScopeEnd)) => (),
            (1, Some(Fx::HoldEnd)) if b.row == scope.row => (),
            (0, None) if b.row == span.to && b.attachment == Some(Attachment::LivenessEnd) && b.ends.is_empty() => last = true,
            // The caller loan's own boundary is still evaluated. It
            // has no last-use event for this parameter.
            (0, None) if b.row == span.to && b.attachment == Some(Attachment::Place) => (),
            _ => return None,
        }
    }
    last.then_some((span.to, scope.row, *site))
}

/// Stage 2h: emits vertical trunk/arm strokes, fork/join slants, and cell-check
/// observations for every prepared span of a single lane.
#[allow(clippy::too_many_arguments)]
fn emit_lane_span_segments(
    cc: &ColCtx<'_>,
    rs: &mut RenderState<'_>,
    cs: &mut ColState<'_>,
    anchors: &SiteLayout,
    lane: &Leg,
    lane_plan: &crate::facts::draw_model::PlaceLane,
    prep: PreparedLaneSpans,
) {
    let hash = cc.hash;
    let data = cc.data;
    let body = cc.body;
    let place = cc.place;
    let rap = cc.rap;
    let plan = cc.plan;
    let recording = cc.recording;
    let body_ix = cc.body_ix;
    let y_of = |line: usize| rs.display.get(&ModelRow(line)).map(|&SvgRow(row)| (row, get_y_axis_pos(row)));
    let vd = rs.vd;
    let body_cols = &rs.body_cols;
    let source_to_panel = &rs.source_to_panel;
    let rctx = &mut *rs.rctx;
    let mut bottom = rs.bottom;
    let strokes = &mut rs.strokes;
    let pending_strokes = &mut rs.pending_strokes;
    let at = &cs.at;
    let neutral_marks = &cs.neutral_marks;
    let cell_check = &mut cs.cell_check;
    let fork_slanted = &mut cs.fork_slanted;
    let trunk_runs = &mut cs.trunk_runs;
    let trunk_lines = &mut cs.trunk_lines;
    let drawn_spans = &mut cs.drawn_spans;
    let arm_segments = &mut cs.arm_segments;
    let break_tracks = &mut cs.break_tracks;
    let arm = lane_plan.arm.as_ref().and_then(|a| Some((a, plan.get(&a.branch)?)));
    let kind_of_arm = arm_kind(body, arm.map(|(a, _)| a.branch));
    let ends_at = |at: &BTreeMap<(Leg, usize), DotEntry>, lane: &Leg, row: usize| cc.ends_at(at, lane, row);
    let lane_of_cell = |leg: &Leg, row: usize| cc.lane_at(leg, row);
    let PreparedLaneSpans {
        x, fork, join, marks, first, last, parent_x, label, seams, spans,
    } = prep;
    // (Another arm's path past the code of the arm the reference ends in.)
    let mut spans = spans;
    let past: Vec<_> = spans.iter().filter(|s| !s.jump).flat_map(|s| reference_ends::inactive(cc, lane, s, at).passed.into_iter()
        .map(|(from, to)| {
            let mut s = s.clone();
            (s.from, s.to, s.jump) = (from.max(s.from), to.min(s.to), true);
            s.sites.rules = vec!["other_arm"];
            s
        })).filter(|s| s.from < s.to).collect();
    spans.extend(past);
    for span in &spans {
        let (from, to) = (span.from.max(first), span.to.min(last));
        if let Some(check) = cell_check.as_mut().filter(|_| !span.jump) {
            if span.from < first { check.cx.undrawn.push((lane.clone(), span.from, first.min(span.to), "outside_marks")); }
            if span.to > last { check.cx.undrawn.push((lane.clone(), last.max(span.from), span.to, "outside_marks")); }
        }
        if from >= to { continue; }
        // An arm that moves a guarded field has finished with that
        // field. A merged observation at the next sibling belongs to
        // the alternatives together, never to the successful move.
        if crate::text_oracle::v2::enabled()
            && !span.jump && span.sites.rules == ["merge"]
            && span.state.init == crate::facts::table::Init::Maybe
            && rap.is_member() && join.is_some_and(|r| r > to)
            && arm.is_some_and(|(a, b)| b.arms.iter().any(|t| t.index == a.index
                && t.rows == Some((from, from))
                && t.exit.as_ref().is_some_and(|s| s.init == crate::facts::table::Init::Moved)))
            && at.get(&(lane.clone(), from)).is_some_and(|e| e.events.contains(&"move")
                && e.events.contains(&"static_reacquire"))
            && !at.keys().any(|(l, r)| l == lane && *r > from)
        {
            continue;
        }
        // (Task A: every stroke of the run names the sites it is drawn from.)
        let span_ident = span_identity(body_ix, &span.sites);
        // D15: a runtime path's jump over rows that never run is drawn
        // beside them, not on them: out of the lane below the row it
        // leaves from, down past the rows, and back in above the row
        // it comes back on, in the state it carries.
        if span.jump {
            // (Not from a dot that ends the place's scope.)
            if at.get(&(lane.clone(), from)).is_some_and(|e| e.events.iter().any(|e| e.ends_with("go_out_of_scope"))
                && !e.events.iter().any(|e| matches!(*e, "acquire" | "copy" | "init_ref_param"))) { continue; }
            let (Some((r1, row_y1)), Some((r2, row_y2))) = (y_of(from), y_of(to)) else { continue };
            // (An arm's jump that starts at its fork or ends at its
            // join leaves or rejoins the lane its branch leaves.)
            let key = arm.map(|(a, _)| a.branch);
            // A break can share its row with the split. Start the jump at
            // that arm’s own release mark, leaving the entry slant intact.
            let from_fork = arm.is_some() && fork == Some(from)
                && !(span.sites.rules == ["break_port"] && anchors.dots.contains_key(&(lane.clone(), from)));
            let to_join = arm.is_some_and(|(a, b)| !crate::facts::draw_model::cells::stub_fork(b.why)
                && b.arms.iter().any(|pa| pa.index == a.index && !pa.leaves_branch())) && join == Some(to);
            // (geoR, D35 a: a `break` from an arm nested in a loop
            // test's arm slants into that test's join port, on the
            // lane the test leaves.)
            let port = (span.sites.rules == ["break_port"]).then(|| plan.iter()
                .find(|(k, b)| b.divides() && b.join == Some(to) && leg_arms(lane).iter().any(|(bk, _)| bk == *k))).flatten()
                .and_then(|(k, b)| Some((anchors.join.get(k).copied()?, anchors.x_of(b.lane.as_ref().unwrap_or(&Leg::default())))));
            // (Any other break: into the dot where its loop or block
            // ends, on the lane drawn there.)
            let onto = (port.is_none() && span.sites.rules == ["break_port"] && crate::text_oracle::v2::enabled())
                .then(|| cc.lane_at(&span.leg, to)).filter(|l| l != lane);
            // (A `continue` joins the pass that goes on, where that one still
            // has a mark of its own on the closing brace.)
            let round = (span.sites.rules == ["break_port"] && crate::text_oracle::v2::enabled()
                && arm.is_some_and(|(a, b)| b.arms.iter().any(|pa| pa.index == a.index && pa.goes_to == Some(to))))
                .then(|| std::iter::successors(Some(lane.parent()), |l| (!l.is_empty()).then(|| l.parent()))
                    .find(|l| !l.is_empty() && anchors.dots.contains_key(&(l.clone(), to)))).flatten();
            let goes_round = round.is_some();
            let (port, onto) = if goes_round { (None, round) } else { (port, onto) };
            let port = port.or_else(|| onto.as_ref().map(|l| (anchors.dots.get(&(l.clone(), to)).copied().unwrap_or(row_y2), anchors.x_of(l))));
            // (A mark there that states only what the loop's own end does, as
            // the end of its borrow: the `break` has that behind it, and
            // joins just below, on the same row.)
            let port = port.map(|(y, px)| {
                let past = |e: &DotEntry| !e.identity.effects.is_empty() && !e.events.contains(&"branch_join")
                    && span.sites.from.and_then(|s| site_location(&body.model, s)).is_some_and(|b| e.identity.effects.iter()
                        .all(|t| t.occurrence.successor.is_some() && !body.model.exec_order.acyclic_reaches(b, t.occurrence.at)));
                let below = !goes_round && onto.as_ref().and_then(|l| at.get(&(l.clone(), to))).is_some_and(past);
                (if below { y + 12 } else { y }, px)
            });
            let y1 = if from_fork { key.and_then(|key| anchors.fork_y(lane, &key)).unwrap_or(row_y1) } else { cc.stroke_end_y(anchors, lane, from, row_y1, true, span.sites.from.filter(|_| from == span.from)) };
            // (A mark that only ends the reference on the way into the other
            // arm isn't on this path: it parts just above. But where another
            // way around ends on that mark, this one goes on from it.)
            let ends_there = span.sites.rules == ["other_arm"] && !spans.iter().any(|s| s.sites.rules == ["other_arm"] && s.to == from) && at.get(&(lane.clone(), from)).is_some_and(|e| !e.identity.effects.is_empty()
                && e.identity.effects.iter().all(|t| matches!(t.role, Fx::BorrowEnd | Fx::HoldEnd) && t.occurrence.successor.is_some()));
            let y1 = if ends_there { y1 - 12 } else { y1 };
            let y2 = if let Some((py, _)) = port { py } else if to_join { key.and_then(|key| anchors.join.get(&key).copied()).unwrap_or(row_y2) } else { cc.stroke_end_y(anchors, lane, to, row_y2, false, span.sites.to.filter(|_| to == span.to)) };
            if y2 <= y1 + 2 * SLANT {
                if let Some((_, px)) = port.filter(|_| y2 > y1 && !from_fork) {
                    // A single row has room only for the slant into the loop exit.
                    let state = state_of(rap, &span.state);
                    let title = stroke_title(body, vd, &body_cols, place, rap, lane, from, &span.state, &state, &lane_of_cell, Some(&span.leg), false, false, from + 1);
                    let mark = stroke_mark(recording, body_ix, hash, lane, from, to, Some(&span.state), None);
                    strokes.push(((x, y1 as f64), (px, y2 as f64)));
                    arm_segments.entry(lane.clone()).or_default().push(PendingArmSeg {
                        seg: layout::BranchSeg {
                            paint_only: false,
                            p1: (x, y1 as f64), p2: (px, y2 as f64), state, title,
                            inactive_arm: None, own_row: false, rows: (r1, r2), provenance: format!(r#" data-rv-leg="{lane}" data-rv-jump="true"{span_ident}{mark}"#),
                        },
                        is_jump: true, sites: (span.sites.from, span.sites.to),
                    });
                }
                continue;
            }
            let (x_in, x_out) = (if from_fork { parent_x } else { x }, if let Some((_, px)) = port { px } else if to_join { parent_x } else { x });
            if from_fork { fork_slanted.insert(lane.clone()); }
            bottom = bottom.max(y2);
            let reserved_state = stroke_permission(body, &vd.state_table, place, lane, from..to, &span.state);
            let state = &reserved_state;
            let shown_state = state_of(rap, state);
            // (D20: the state and the note are separate sentences.)
            let base = stroke_title(body, vd, &body_cols, place, rap, lane, from, state, &shown_state, &lane_of_cell, Some(&span.leg), false, false, from + 1);
            // (The rows it goes around are the dead regions' rows
            // between its ends, not every row there: a block's
            // closing row, where its `let` finishes, runs.)
            let jumped: Vec<(usize, usize)> = body.dead_regions.iter()
                .map(|r| (r.rows.0.max(from + 1), r.rows.1.min(to - 1))).filter(|(lo, hi)| lo <= hi)
                .filter_map(|(lo, hi)| Some((*source_to_panel.get(&lo)?, *source_to_panel.get(&hi)?))).collect();
            // (vfix7: the code among them no path reaches, which
            // the borrow checker doesn't check.)
            let unreachable: Vec<(usize, usize)> = body.dead_regions.iter().flat_map(|r| r.unreachable.iter())
                .map(|&(lo, hi)| (lo.max(from + 1), hi.min(to - 1))).filter(|(lo, hi)| lo <= hi)
                .filter_map(|(lo, hi)| Some((*source_to_panel.get(&lo)?, *source_to_panel.get(&hi)?))).collect();
            // (geoM: a `break`'s path, beside the code it skips.)
            let is_break_jump = |o: &crate::facts::draw_model::LaneSpan| (o.sites.rules == ["break"] || o.sites.rules == ["loop_exit"] || o.sites.rules == ["break_port"])
                && body.exits.get(&o.from.max(first)).is_some_and(|e| e.iter().any(|x| matches!(x, Exit::BreakLoop | Exit::BreakBlock)));
            let where_ends = if span.sites.rules != ["break"] { "loop" } else { "block" };
            let break_note = |from: usize| format!("This path leaves through the `break` at L{} and goes on where the {where_ends} ends, without running the code in between.", crate::row_space::shown_line(from));
            // (lfN, R9: the `break`s of this lane that jump to the same
            // row each keep their own leg beside the code they skip,
            // with its own account, nested: the earliest outermost,
            // each later one inside it, so no two legs are drawn over
            // the same rows at one x and none crosses another. They
            // meet only at the join's dot, where the paths meet. One
            // shared leg would join two legs with no dot of the column
            // (D29: a join is a mark).)
            let mut group: Vec<usize> = if is_break_jump(span) {
                spans.iter().filter(|o| o.jump && o.to == span.to && is_break_jump(o)
                    && o.from.max(first) < o.to.min(last)).map(|o| o.from.max(first)).collect()
            } else { Vec::new() };
            group.sort_unstable();
            group.dedup();
            let rank = group.iter().position(|&f| f == from).unwrap_or(0);
            let jx = x + JUMP_DX * (group.len().max(1) - rank) as f64 / group.len().max(1) as f64;
            // A jump around an entire loop body must clear both
            // shoulders of each fork inside it, even when the loop
            // itself is on the main column.
            let jx = if crate::text_oracle::v2::enabled() && lane.is_empty()
                && group.len() <= 1 && span.sites.rules == ["loop_exit"]
            {
                dividing(plan, lane).into_iter()
                    .filter(|(_, b)| b.fork.is_some_and(|r| from < r && r < to)
                        && b.join.is_some_and(|r| r < to))
                    .flat_map(|(key, b)| b.arms.iter().map(move |a| arm_lane(lane, key, a.index)))
                    .map(|leg| anchors.x_of(&leg))
                    .filter(|&port| port >= jx)
                    // Leave a full dash at the outer bend.
                    .map(|port| port + JUMP_DX + 4.0)
                    .fold(jx, f64::max)
            } else { jx };
            // The live reference bracket runs on the right of the
            // trunk. Send a break past a reborrow on the free side.
            let jx = if crate::text_oracle::v2::enabled() && lane.is_empty() && rap.is_ref()
                && jx == x + JUMP_DX && group.len() == 1 && x_in == x && x_out == x
                && spans.iter().any(|other| !other.jump && other.state.reference_live == Some(true)
                    && (other.state.mutable || state.mutable) && other.from < to && from < other.to)
            { x - JUMP_DX } else if span.sites.rules == ["other_arm"] { x - JUMP_DX - 10. * reference_ends::level(&spans, span.from, span.to) as f64 } else { jx };
            // A break that goes on in another lane, past a loop or block
            // the place doesn't divide at, takes the clearest way down.
            let jx = if let Some((_, px)) = port.filter(|_| onto.is_some() && !from_fork) {
                let (start, end) = ((x, y1 as f64), (px, y2 as f64));
                let jx = break_tracks::place(cc, anchors, lane, start, end, break_tracks);
                break_tracks.extend(break_tracks::pieces(start, jx, end));
                jx
            } else { jx };
            let note = if is_break_jump(span) { break_note(from) }
            else if span.sites.rules == ["other_arm"] { "This path doesn't run the code beside this line.".to_owned() }
            else if span.sites.rules == ["break"] || span.sites.rules == ["loop_exit"] || span.sites.rules == ["break_port"] {
                "This path leaves the loop at its head and goes on where the loop ends, without running the loop's body.".to_owned()
            } else if jumped.is_empty() { crate::svg_generator::hover_messages::jump_stroke_note(&[(from + 1, to - 1)], &unreachable) }
            else { crate::svg_generator::hover_messages::jump_stroke_note(&jumped, &unreachable) };
            let title = format!("{}. {}", base.trim_end_matches('.'), note);
            // (geo11 item 2: a jump's stroke is drawn as the span's stroke
            // would be, `partly_holds_no_resource`: an enum whose payload
            // may have been moved out holds no resource for sure, never in
            // the owner's style. Its title is the state's, as before.)
            let shown_state = if fork_paths::payload(cc, at, lane, span, state)
                || state.partial && !rap.is_ref()
                && (cc.empty_box(vd, state) || partly_holds_no_resource(body, &vd.state_table, place, lane, from, state, &lane_of_cell, Some(&span.leg), false, false,
                    at.get(&(lane.clone(), to)).is_some_and(|e| e.drop))) {
                State::FullPrivilege { s: LineState::Uninit }
            } else { shown_state };
            let pieces = [(x_in, y1, jx, y1 + SLANT, title.clone()), (jx, y1 + SLANT, jx, y2 - SLANT, title.clone()), (jx, y2 - SLANT, x_out, y2, title.clone())];
            // (geoM: a `break`'s path is one path of a conditional,
            // drawn beside the lane: a branch line, on the trunk too.)
            let kind = if lane.is_empty() && span.sites.rules != ["break"] && span.sites.rules != ["loop_exit"] && span.sites.rules != ["break_port"] && span.sites.rules != ["other_arm"] { rv_attrs::LINE } else { rv_attrs::BRANCH_LINE };
            // A loop-local value can be dropped on a break and moved on
            // the ordinary path. Only the first bend carries the value
            // on this jump. What remains points back to the lexical end.
            let ends_on_break = crate::text_oracle::v2::enabled()
                && lane.is_empty()
                && is_break_jump(span)
                && at.get(&(lane.clone(), from)).is_some_and(|d|
                    d.events.contains(&"break_jump")
                    && d.events.contains(&"exit_path_drop")
                    && d.identity.effects.iter().any(|e| matches!(e.role,Fx::Drop|Fx::TempDrop)
                        && e.occurrence.exit.is_some() && e.occurrence.successor.is_none()));
            for (piece, (x1, y1, x2, y2, title)) in pieces.into_iter().enumerate() {
                let shown_state = if ends_on_break && piece != 0 {
                    State::FullPrivilege { s: LineState::Gray }
                } else {
                    shown_state.clone()
                };
                let mark = stroke_mark(recording, body_ix, hash, lane, from, to, Some(state), None);
                strokes.push(((x1, y1 as f64), (x2, y2 as f64)));
                let rv = Rv::new(kind).state(&shown_state).var_for(*rap.hash(), rap.name(), &rctx.column_ids).rows(r1, r2).identity(&format!("{span_ident}{mark}")).attrs();
                // Close the bends of a solid jump on the main column.
                // Leave hollow rails and dashed jumps untouched.
                let rv = if crate::text_oracle::v2::enabled() && lane.is_empty() && (rap.is_mut() || rap.is_mutref())
                    && matches!(shown_state, State::FullPrivilege { s: LineState::Full })
                {
                    format!(r#"{rv} stroke-linecap="round""#)
                } else { rv };
                let line = VerticalLineData {
                    line_class: String::new(), hash, x1, x2, y1, y2,
                    title: title.clone(), opacity: 1.0, dasharray: "none".to_owned(),
                    rv: format!(" data-rv-leg=\"{lane}\" data-rv-jump=\"true\"{rv}"),
                };
                if lane.is_empty() {
                    let (owner_key, is_member) = line_panel_key(rap, data);
                    pending_strokes.push(PendingStroke::Line(PendingLine {
                        owner_key, is_member, hash, rap: rap.clone(), data: data.clone(), state: shown_state.clone(),
                        line, display_rows: (r1, r2), is_jump: true, kind, sites: (span.sites.from, span.sites.to),
                    }));
                } else {
                    arm_segments.entry(lane.clone()).or_default().push(PendingArmSeg {
                        seg: layout::BranchSeg {
                            paint_only: false,
                            p1: (x1, y1 as f64), p2: (x2, y2 as f64), state: shown_state.clone(), title: line.title,
                            inactive_arm: None, own_row: false, rows: (r1, r2), provenance: format!(" data-rv-leg=\"{lane}\" data-rv-jump=\"true\"{span_ident}{mark}"),
                        },
                        is_jump: true,
                        sites: (span.sites.from, span.sites.to),
                    });
                }
            }
            drawn_spans.entry(lane.clone()).or_default().push((from, to));
            continue;
        }
        let mut cuts: Vec<usize> = vec![from, to];
        if crate::text_oracle::v2::enabled(){
            // An unchanged state on the chosen leg can cross lines
            // occupied by a sibling. A hover target must not straddle
            // the fork, merge or a loop back edge. Use the same arm
            // extents as the layout and the branch keys from HIR.
            let mut add=|cut:usize|{
                if from<cut && cut<to && y_of(cut).is_some(){cuts.push(cut)}
            };
            for branch in plan.values(){
                for cut in branch.fork.into_iter().chain(branch.join){add(cut);}
                for (lo,hi) in branch.arms.iter().filter_map(|arm|arm.rows){
                    add(lo);add(hi);
                }
            }
            for &(first,last) in body.loop_heads.values(){add(first);add(last)}
            // loop_heads has the desugared iterator heads. Also cut
            // at ordinary loop and while latches in source row space.
            for &row in &body.model.loop_rows{add(row)}
        }
        // (A lender-write dot changes nothing of the place: its
        // stroke runs on through it, one stroke with one account.)
        let neutral = |m: usize| !seams.contains(&m) && neutral_marks.contains(&(lane.clone(), m))
            && at.get(&(lane.clone(), m)).is_some_and(|e| e.events == ["write_through_ref"]);
        cuts.extend(marks.iter().copied().filter(|&m| !neutral(m)).chain(seams.iter().copied()).filter(|&m| m > from && m < to));
        cuts.sort_unstable();
        cuts.dedup();
        let inactive = reference_ends::inactive(cc, lane, span, at).rows;
        for piece in cuts.windows(2) {
            let (p, q) = (piece[0], piece[1]);
            if lane.0.is_empty() && cc.forked.iter().any(|id|assertions::returning(cc,id)
                .is_some_and(|(a,b,_)|a<=p && q<=b)) {continue}
            if inactive.iter().any(|&(lo, hi)| lo <= p && q <= hi) {
                if let Some(check) = cell_check.as_mut() { check.cx.undrawn.push((lane.clone(), p, q, "reference_ended_on_arm")); }
                continue;
            }
            // A line doesn't go on from a dot that ends its scope
            // (unless the same dot gives it a new value).
            if at.get(&(lane.clone(), p)).is_some_and(|e| e.events.iter().any(|e| e.ends_with("go_out_of_scope"))
                && !e.events.iter().any(|e| matches!(*e, "acquire" | "copy" | "init_ref_param"))) {
                if let Some(check) = cell_check.as_mut() { check.cx.undrawn.push((lane.clone(), p, q, "after_scope_end_dot")); }
                continue;
            }
            // (A dot that gives the place its value starts the line.)
            let gives_value = at.get(&(lane.clone(), p)).is_some_and(|e|
                e.events.iter().any(|e| matches!(*e, "acquire" | "copy" | "init_ref_param")));
            let entering = span.arrival == Arrival::Fork && p == span.from;
            let state = span.piece_state(q);
            let (Some((r1, row_y1)), Some((r2, row_y2))) = (y_of(p), y_of(q)) else { continue };
            // An arm's ends at its fork and join are slanted back to
            // the lane it leaves.
            // (Not where the run starts at its own port on the fork
            // row: an effect on the arm's lane at the split, a pattern
            // binding or a staged arm value. The stroke starts at that
            // mark; the slant into it is the arm's entry edge, drawn
            // in the state the arm is entered with, `entry_slants`.)
            // (The run arrives at an observation of the arm's own
            // route, `Arrival::Boundary`, on the arm's port in the
            // fork row's band: not at the fork, `Arrival::Fork`.)
            let own_port = p == span.from && span.arrival == Arrival::Boundary && anchors.dots.contains_key(&(lane.clone(), p));
            let from_fork = arm.is_some() && fork == Some(p) && !own_port;
            if from_fork { fork_slanted.insert(lane.clone()); }
            // (An arm whose path leaves the branch never reaches the join.)
            // (geo7b: nor an edge fork's stub, `cells::EDGE_FORK`, that
            // ends on an implicit `else`'s join row: it ends at its
            // end's mark on the row, as an exit's stub does.)
            let to_join = arm.is_some_and(|(a, b)| !crate::facts::draw_model::cells::stub_fork(b.why)
                && b.arms.iter().any(|pa| pa.index == a.index && !pa.leaves_branch())) && join == Some(q);
            let key = arm.map(|(a, _)| a.branch);
            let y1 = if from_fork { key.and_then(|key| anchors.fork_y(lane, &key)).unwrap_or(row_y1) } else { cc.stroke_end_y(anchors, lane, p, row_y1, true, span.sites.from.filter(|_| p == span.from)) };
            let y2 = if to_join { key.and_then(|key| anchors.join.get(&key).copied()).unwrap_or(row_y2) } else { cc.stroke_end_y(anchors, lane, q, row_y2, false, span.sites.to.filter(|_| q == span.to)) };
            // A back edge can still carry the intact value, while the
            // exits disagree because one of them consumed it. Begin
            // the dashed continuation at the end of that back edge.
            let y1 = if crate::text_oracle::v2::enabled() && lane.is_empty() && !span.jump
                && state.init == crate::facts::table::Init::Maybe && p > 0 && !rap.is_ref()
            {
                trunk_lines.last().filter(|(_, prev, (_, end), _, _, sites)| {
                    *end + 1 == p && prev.x2 == x && prev.y2 < y1
                        && at.get(&(lane.clone(), *end)).is_some_and(|e| {
                            e.at.is_empty() && (
                                ((e.events == ["loop_end"] || e.events == ["branch_join"]
                                    && place.plan.lanes.values().flat_map(|l| &l.spans).any(|s| s.jump && s.to == *end && s.sites.rules == ["break_port"]))
                                    && at.get(&(lane.clone(), p))
                                    .is_some_and(|next| next.events == ["branch_join"]))
                                || (e.events == ["owner_go_out_of_scope"] && span.from == *end
                                    && sites.1.is_some() && sites.1 == span.sites.from
                                    && span.sites.rules == ["scope_end"]))
                        }) && spans.iter().any(|s| !s.jump && s.to == *end && has_value(&s.state)
                            && s.sites.rules.contains(&"latch"))
                }).map_or(y1, |(_, prev, ..)| prev.y2)
            } else {y1};
            // A break reaching the first observation past the loop
            // can be cut at its brace. Close only a gap carried by the
            // same leg and state, with a real destination at that site.
            let end = (|| {
                if !crate::text_oracle::v2::enabled() || !lane.is_empty() || span.jump || q != span.to
                    || span.state.init != crate::facts::table::Init::Maybe
                    || !span.leg.0.iter().any(|(key, index)| plan.get(key).is_some_and(|pb|
                        pb.arms.iter().any(|arm| arm.index == *index && arm.breaks_to == Some(q))))
                {
                    return None;
                }
                let next = spans.iter().filter(|s| !s.jump && s.from >= q).min_by_key(|s| s.from)?;
                if next.from <= q || next.state != span.state || next.leg != span.leg {
                    return None;
                }
                let to = span.sites.to?;
                let arrival = place.observations.get(&span.leg)?.iter().find(|o| o.site == to)?;
                if arrival.row != next.from || arrival.state.as_ref() != Some(&span.state) {
                    return None;
                }
                let row_y = y_of(next.from)?.1;
                Some(cc.stroke_end_y(anchors, lane, next.from, row_y, true, next.sites.from))
            })();
            let y2 = end.unwrap_or(y2);
            if y2 <= y1 { continue; }
            bottom = bottom.max(y2);
            // (K7: the reservation its cells carry, for every part drawn below.)
            let reserved_state = stroke_permission(body, &vd.state_table, place, lane, p..q, state);
            let state = &reserved_state;
            let shown_state = state_of(rap, state);
            let kind = if lane.is_empty() { rv_attrs::LINE } else { rv_attrs::BRANCH_LINE };
            // An arm's stroke is a branch line's `line` part, as the
            // default draws it (the checks read arms by it).
            // (Only where the stroke is one `<line>` carrying the
            // attributes; a hollow or lent stroke's are on its group.)
            let rv_in = |shown: &State, part: Option<&'static str>| {
                let rv = Rv::new(kind).state(shown).var_for(*rap.hash(), rap.name(), &rctx.column_ids).rows(r1, r2).identity(&span_ident);
                match part { Some(part) => rv.part(part).attrs(), None => rv.attrs() }
            };
            // The slants into and out of an arm's column end at its
            // column's top and bottom; the column runs straight
            // between them (and through each row's middle).
            let mut parts: Vec<(f64, i64, f64, i64, String, Permission)> = Vec::new();
            let mut top = y1;
            let seg_title = || stroke_title(body, vd, &body_cols, place, rap, lane, p, state, &shown_state, &lane_of_cell, Some(&span.leg), entering, gives_value, q);
            // (lv2: the stroke from the fork down to the arm's first mark
            // stands for the same path into the arm as its slant: where the
            // loans live on that path leave the place in another state than
            // the span's cell, `slant_permission`, both are drawn and titled
            // in it.)
            let mut entry_state: Option<Permission> = None;
            let arm_first_row = arm.and_then(|(a, b)| b.arms.iter().find(|pa| pa.index == a.index)?.rows).map(|(lo, _)| lo);
            if from_fork {
                // (S2: inside a staged `let` initializer the binding
                // doesn't exist yet: the slant states the arm's value
                // as the stroke does, never that the binding owns it.)
                let staged = place.boundaries.iter().any(|o| o.staged.is_some_and(|sb| o.row <= p && p < sb.row));
                // (lv1: an owner's slant into a labelled arm is drawn and
                // titled in the state the loans live on that path leave it
                // in: a loan rustc ends on the way into the arm restricts
                // nothing there.)
                let plain = !(staged || rap.is_ref() || rap.is_closure() || state.init == crate::facts::table::Init::Maybe || state.partial);
                let slant_state = if plain && label.is_some() { slant_permission(body, &vd.state_table, place, lane, p..q, state) } else { state.clone() };
                // (No entry observation, a let chain's arm: as its slant, lv2.)
                let down = arm_stroke_permission(body, &vd.state_table, place, lane, p..q, state).unwrap_or_else(|| slant_state.clone());
                if plain && label.is_some() && down != *state { entry_state = Some(down); }
                // (A reference's slant says what its stroke says: its
                // kind, what it allows and what it can refer to; an
                // owner's, who keeps it borrowed on the stroke, sk1.)
                let title = label.as_deref().map_or_else(&seg_title, |label| {
                    let path = crate::svg_generator::hover_messages::state_arm_split(label, kind_of_arm);
                    // (OWN.C3, OWN.C2, mf7: a maybe or partly moved state says
                    // why, or which part left, as its stroke does.)
                    // (OWN.C5: a closure's, what it captures, as its stroke does.)
                    if !plain { return crate::svg_generator::svg_frontend::statement::then_sentence(&path, &seg_title()); }
                    with_slant_loans(body, &vd.state_table, &body_cols, place, rap, lane, p..q, state,
                        crate::svg_generator::svg_frontend::statement::then_sentence(&path, &connector_title(body, &vd.state_table, place, rap, lane, p..q, &slant_state, true)))
                });
                top = anchors.top.get(lane).copied().unwrap_or(y1 + SLANT).clamp(y1, y2);
                parts.push((parent_x, y1, x, top, title, slant_state));
            } else if arm_first_row.is_some_and(|lo| p < lo && q <= lo) {
                // (A later arm's entry stretch below an inactive gray section,
                // e.g. arm `1` at L8-9 when `match` forked at L7: still strictly
                // before the arm's own first mark, so use `arm_stroke_permission`
                // just as a `from_fork` entry stretch does.)
                let staged = place.boundaries.iter().any(|o| o.staged.is_some_and(|sb| o.row <= p && p < sb.row));
                let plain = !(staged || rap.is_ref() || rap.is_closure() || state.init == crate::facts::table::Init::Maybe || state.partial);
                if plain && label.is_some() {
                    if let Some(down) = arm_stroke_permission(body, &vd.state_table, place, lane, p..q, state) {
                        if down != *state { entry_state = Some(down); }
                    }
                }
            }
            let bottom_y = if to_join { anchors.bottom.get(lane).copied().unwrap_or(y2 - SLANT).clamp(top, y2) } else { y2 };
            // (G3: an arm's stroke beside a sibling arm's code, the
            // stretch into a one-row arm from the row above it,
            // names its path: the row doesn't show it.)
            // (A sibling's code on the row: a one-row arm's, or a row
            // inside its rows, not the brace row one arm ends and the
            // next begins on.)
            let beside_sibling = arm.is_some_and(|(a, b)| (p..q).any(|r| b.arms.iter()
                .any(|s| s.index != a.index && s.rows.is_some_and(|(lo, hi)| lo == r && hi == r || lo < r && r < hi))));
            let vertical_title = || match label.as_deref().filter(|l| beside_sibling && !l.is_empty()) {
                Some(label) => format!("{}: {}", crate::svg_generator::hover_messages::on_arm_path(label, styled_name_html), seg_title()),
                None => seg_title(),
            };
            match &entry_state {
                Some(es) if bottom_y > top => {
                    let own = stroke_title(body, vd, &body_cols, place, rap, lane, p, es, &state_of(rap, es), &lane_of_cell, Some(&span.leg), entering, gives_value, q);
                    let title = match label.as_deref().filter(|l| beside_sibling && !l.is_empty()) {
                        Some(label) => format!("{}: {}", crate::svg_generator::hover_messages::on_arm_path(label, styled_name_html), own),
                        None => own,
                    };
                    parts.push((x, top, x, bottom_y, title, es.clone()));
                }
                _ => if bottom_y > top { parts.push((x, top, x, bottom_y, vertical_title(), state.clone())); },
            }
            // An arm's dot on its join row sits where the slant to
            // the join starts: the slant shows the state that dot
            // leaves, and there is none where it leaves no value
            // (a one-line `else { take(s); }` moves s there).
            let left = at.contains_key(&(lane.clone(), q)).then(|| place.legs.get(&span.leg)
                    .and_then(|ivs| ivs.iter().filter(|iv| iv.from == q).last()))
                .flatten().map(|iv| iv.state.clone());
            // (What the dot on the join row leaves is asked at that row, as
            // the stroke's own state is below: `Some(s) => f(s),` moves
            // the payload there and leaves nothing to use.)
            let mut emptied: Option<Permission> = None;
            if to_join && left.as_ref().is_none_or(has_value) && !ends_at(&at, lane, q) {
                let out = left.filter(has_value).unwrap_or_else(|| state.clone());
                if crate::text_oracle::v2::enabled() && out != *state && out.partial && !rap.is_ref()
                    && partly_holds_no_resource(body, &vd.state_table, place, lane, q, &out, &lane_of_cell, None, false, false, false)
                {
                    emptied = Some(out.clone());
                }
                let out_title = || if out == *state { seg_title() } else {
                    stroke_title(body, vd, &body_cols, place, rap, lane, q, &out, &state_of(rap, &out), &lane_of_cell, None, false, false, q)
                };
                let named_move = label.as_deref().filter(|_| out.partial && !rap.is_ref()
                    && !entry_join_maybe(body, &vd.state_table, place, lane, p, &lane_of_cell))
                    .and_then(|label| {
                        let current = out_title();
                        let generic = crate::svg_generator::hover_messages::state_unnamed_part(rap.name(), false);
                        (current == generic || moved_part_title(body, &vd.state_table, place, rap, false, None).as_ref() == Some(&current))
                            .then(|| moved_part_title(body, &vd.state_table, place, rap, false, Some((label, p)))).flatten()
                    });
                let title = if let Some(title) = named_move { title } else { match label.as_deref() {
                    // (with the state the dot left, where it changed)
                    Some(label) if out != *state => crate::svg_generator::svg_frontend::statement::then_sentence(&crate::svg_generator::hover_messages::state_arm_join(label, kind_of_arm), &out_title()),
                    Some(label) => {
                        let path = crate::svg_generator::hover_messages::state_arm_join(label, kind_of_arm);
                        // (S2: not the binding's value or reference yet, before its `let` finishes:
                        // the arm's value, as its stroke says it.)
                        let staged = place.boundaries.iter().any(|b| b.staged.is_some_and(|sb| b.row <= p && p < sb.row));
                        let unnamed = out.partial && entry_join_maybe(body, &vd.state_table, place, lane, p, &lane_of_cell);
                        if staged || rap.is_ref() || rap.is_closure() || out.init == crate::facts::table::Init::Maybe || out.partial && !unnamed { crate::svg_generator::svg_frontend::statement::then_sentence(&path, &seg_title()) } else {
                            // (intK: after an entry join some way into which
                            // leaves the place whole, a part may have been moved.)
                            let held = if out.partial && entry_join_maybe(body, &vd.state_table, place, lane, p, &lane_of_cell) {
                                crate::svg_generator::hover_messages::state_unnamed_part(rap.name(), true)
                            } else { connector_title(body, &vd.state_table, place, rap, lane, p..q, &out, false) };
                            let held = explain_vague(body, &vd.state_table, place, rap, lane, p, q, &out, held);
                            with_stroke_loans(body, &vd.state_table, &body_cols, place, rap, lane, p..q, &out, crate::svg_generator::svg_frontend::statement::then_sentence(&path, &held))
                        }
                    },
                    None => out_title(), }
                };
                parts.push((x, bottom_y, parent_x, y2, title, out));
            }
            // (An enum whose payload may have been moved out, `opt` after
            // a `match` that moves it on one arm, is drawn as a value
            // that may have been moved is: never in the owner's style,
            // which says it holds its resource. A struct a field of
            // which may have been moved keeps the owner's: it still
            // owns its other fields.)
            // (geo11 item 2: so is such an enum whose stroke ends in a drop
            // of what may be left, D5's drop flag, `o` at its scope end after
            // `else if let Some(x) = o`: on the stroke it may hold nothing,
            // as its title says, and a value that may have been moved whole
            // is drawn so up to such a drop too, `state_of`. The end dot
            // says what the drop flag drops. Not a struct, tuple or array
            // there: `Cell::enum_payload_part`.)
            // (lv1 item 3: so is one whose part an or-pattern's alternative
            // moved, `(Some(x), _) | (_, Some(x))`: only the alternative that
            // matches runs, so t.1 may have been moved, as its title says,
            // though the row's cell, the second alternative's, has it moved.)
            let maybe_part = !rap.is_ref()
                && partly_holds_no_resource(body, &vd.state_table, place, lane, p, state, &lane_of_cell, Some(&span.leg), entering, gives_value,
                    at.get(&(lane.clone(), q)).is_some_and(|e| e.drop));
            for (x1, y1, x2, y2, title, part_state) in parts {
                let title = examples::stroke(body, &vd.state_table, place, lane, span, p..q, &part_state, entering,
                    arm.is_some_and(|(a,b)| b.arms[a.index].returns && b.arms[a.index].leaves_branch()), noun(rap), &title).unwrap_or(title);
                let shown_part = if fork_paths::payload(cc, at, lane, span, &part_state)
                    || maybe_part && part_state == *state && part_state.partial
                    || emptied.as_ref() == Some(&part_state) { State::FullPrivilege { s: LineState::Uninit } } else { state_of(rap, &part_state) };
                let mut claim_attr = String::new();
                if let Some(reg) = &body.claims {
                    use crate::facts::claims::{LaneId, MarkRef};
                    use crate::svg_generator::hover_messages as hm;
                    // Match only the exact producer fragment, never infer
                    // the subject, arm or MIR home from rendered text.
                    // Keep the same whole-owner observations across a change
                    // of noun. The payload question is separate from occupancy.
                    let conditional = rap.holds_value() && !rap.drops_nothing() && !rap.is_copy_owner();
                    let owner = if conditional { hm::state_full_privilege_value(rap.name()) }
                        else { hm::state_full_privilege(rap.name()) };
                    let staged = place
                        .boundaries
                        .iter()
                        .filter_map(|b| b.staged.map(|sb| (b.row, sb)))
                        .find(|(start, sb)| *start <= p && p < sb.row)
                        .map(|(_, sb)| sb);
                    let fragment = if let Some(sb) = staged.filter(|sb| sb.pattern.is_none()) {
                        let when = if sb.init == crate::facts::draw_model::LetInit::Branch {
                            hm::staged_observation(rap.name())
                        } else { hm::staged_binding_when(rap.name(), None, sb.init) };
                        // The arm value and the later binding form one
                        // proposition. Carry both through label folding.
                        let arm = title.rfind("This branch's value ")
                            .filter(|&i| i == 0 || title[..i].ends_with(". "))
                            .map(|i| &title[i..])
                            .filter(|value| value.trim_end_matches('.').ends_with(&when));
                        title.contains(&when).then(|| (ClaimTemplate::Init(sb.at),
                            arm.unwrap_or(&when).to_owned()))
                    } else {
                        title.contains(&owner).then_some((ClaimTemplate::Owns, owner))
                    };
                    let typed = &body.model.sites.places[place.place_ix.0 as usize].typed;
                    if let [subject] = typed.as_slice() {
                        use crate::facts::claims::fam1::P;
                        enum Proof {
                            Solver(ClaimTemplate),
                            Binding { fields: Vec<usize>, lent: Option<Location> },
                        }
                        let mut fragments = Vec::new();
                        if subject.projection.is_empty() {
                            fragments.extend(fragment.map(|(t, text)| (vec![Proof::Solver(t)], text)));
                        }
                        // Only the bare state. A compound title also promises
                        // something about a path, a lender or a payload.
                        let fields = text_claims::Binding::fields(subject);
                        let reference = subject.projection.is_empty() && rap.is_ref()
                            && ([true, false].into_iter().any(|copy| {
                                let prefix = if rap.is_mutref() { hm::state_mut_ref_full_privilege(rap.name(), copy) }
                                    else { hm::state_static_ref_full_privilege(rap.name(), copy) };
                                title.starts_with(&prefix)
                            }) || (rap.is_mutref() && title.starts_with(&hm::state_mut_ref_shared_slot(rap.name()))));
                        if let Some(path) = fields.as_ref().filter(|_| reference
                            || title == hm::state_full_privilege_copyable(rap.name())
                            || (!conditional || !subject.projection.is_empty()) && title == hm::state_full_privilege_value(rap.name())
                            || !subject.projection.is_empty() && title == hm::state_full_privilege(rap.name())) {
                            fragments.push((vec![Proof::Binding { fields: path.clone(), lent: None }], title.clone()));
                        }
                        // Use the same typed observation as the title. Match
                        // only the wording family here, never a holder name.
                        // Slants can have their own cell and permission.
                        let other = title.contains("Its line goes on because");
                        let held = title.contains("The borrow checker keeps ") && title.contains(" borrowed while ");
                        let lent = title.contains(" stays borrowed while ") && title.contains(" are in use")
                            || title.contains(" borrowed by closure ")
                            || title.contains(" stays borrowed while any of these holders ")
                            || title.contains(" stays mutably borrowed during iteration")
                            || title.contains(" stays mutably borrowed while closure ")
                            || title.contains(" borrowed by the `for` loop's iterator");
                        let direct = fragments.is_empty() && fields.is_some() && !rap.is_ref() && !lent && !held && !other
                            && (title.contains(" holds a shared borrow") || title.contains("can't be used until the borrow ends"));
                        if (other || held || lent || direct) && part_state == *state {
                            if let Some(cell) = stroke_cell(body, &vd.state_table, place, lane, p, state,
                                &lane_of_cell, Some(&span.leg), entering, gives_value).and_then(|obs| obs.cell.ok()) {
                                let loans: BTreeSet<_> = if other || held {
                                    cell.holds.iter().copied().collect()
                                } else {
                                    cell.lent.iter().map(|l| l.loan).collect()
                                };
                                let pred = if other { P::OtherPath } else { P::InUse };
                                if direct {
                                    if let ([loan], Some(fields)) = (cell.lent.as_slice(), fields) {
                                        if let Some(issue) = vd.state_table.loan(body.function, loan.loan).and_then(|l| l.issue) {
                                            fragments.push((vec![Proof::Binding { fields, lent: Some(issue) }], title.clone()));
                                        }
                                    }
                                } else if !loans.is_empty() {
                                    let templates = loans.into_iter().map(|k| Proof::Solver(ClaimTemplate::Loan(k, pred))).collect();
                                    fragments.push((templates, title.clone()));
                                }
                            }
                        }
                        for (templates, text) in fragments {
                            let lane_id =
                                crate::facts::claims::lanes(&body.model).position(|l| std::ptr::eq(l, lane_plan));
                            let marks = lane_id
                                .zip(span.sites.from.zip(span.sites.to))
                                .map(|(i, (from, to))| MarkRef::Stroke { lane: LaneId(i as u32), from, to });
                            let qualifier = label
                                .as_ref()
                                .map(|l| hm::on_arm_path(l, styled_name_html))
                                .filter(|q| title.contains(q));
                            // Index the actual winning runs selected by lane_plan.
                            // A geometric split inside one run retains that run's
                            // cuts. Never search for a nearby MIR source line.
                            // Equal permissions can hide a new reaching
                            // definition. Keep one physical stroke and
                            // separate proof obligations at every change.
                            let sites = &body.model.sites;
                            let defs = |id| sites.get(id).value.as_ref()?.definitions.as_ref().ok();
                            let mut runs: Vec<Option<(_,_,Leg)>> = Vec::new();
                            if span.pieces.is_empty() {
                                runs.push(span.sites.from.zip(span.sites.to).map(|(a,b)| (a,b,span.leg.clone())));
                            }
                            for (_,leg,from,to) in span.pieces.iter().filter(|(row,..)| (p..q).contains(row)) {
                                if let (Some(Some((head,tail,prev))), Some(a), Some(b)) = (runs.last_mut(), *from, *to) {
                                    // Even a shared endpoint can be the store
                                    // that starts a different value's run.
                                    let changed = defs(*head).zip(defs(a)).is_some_and(|(x,y)| x != y);
                                    if !changed && leg == prev && (a == *tail || defs(a).is_some_and(|d| Some(d) == defs(*tail))) {
                                        *tail = b;
                                        continue;
                                    }
                                }
                                runs.push(from.zip(*to).map(|(a,b)| (a,b,leg.clone())));
                            }
                            // cuts are sorted and deduplicated. Equal MIR
                            // endpoints still have a piece and become a point
                            // in stroke(). Preserve missing planner sites.
                            if runs.is_empty() { runs.push(None) }
                            let mut tokens = Vec::new();
                            for template in templates {
                                for segment in &runs {
                                    use crate::facts::claims;
                                    let segment = segment.clone().map(|(a,b,leg)| claims::segment(&body.model,a,b,leg));
                                    let template = match &template {
                                        Proof::Solver(t) => *t,
                                        Proof::Binding { fields, lent } => {
                                            let binding = text_claims::Binding::Holds {
                                                mark: marks, segment, fields: fields.clone(), lent: *lent,
                                            };
                                            tokens.push(reg.binding(&body.model, binding, subject.local, rap.name()));
                                            continue;
                                        }
                                    };
                                    tokens.push(reg.record(&body.model, ClaimRequest {
                                        source_use: None,
                                        segment,
                                        template,
                                        local: subject.local,
                                        marks: marks.into_iter().collect(),
                                        leg: lane.clone(),
                                        slot: styled_name_html(rap.name()),
                                        qualifier: qualifier.clone(),
                                    }));
                                }
                            }
                            text_claims::attach(
                                &mut claim_attr,
                                &[crate::svg_generator::svg_frontend::statement::Seg {
                                    tokens,
                                    qualifier: qualifier.unwrap_or_default(),
                                    text,
                                }],
                            );
                        }
                    }
                }
                // A value assigned in an else-if can reach the join over
                // a returning else. Keep its sites but name the precise
                // selected arm and show a pause over the code it skips.
                let skipped = if matches!(shown_part, State::FullPrivilege { s: LineState::Full }) {
                    late_else::bypass(cc, lane, span, p..q)
                } else { None };
                let (leg, shown_part) = if skipped.is_some() {
                    (&span.leg, State::FullPrivilege { s: LineState::Gray })
                } else { (lane, shown_part) };
                let mark = stroke_mark(recording, body_ix, hash, leg, p, q, Some(&part_state), skipped);
                // (On a lane of its own the arm's painter names the arm. Here the
                // stroke is still that arm's, on a line that doesn't fork.)
                let trunk_skip = skipped.is_some() && lane.is_empty();
                let (title, kind) = match skipped.filter(|_| trunk_skip) {
                    Some(arm) => (crate::svg_generator::svg_frontend::statement::serialize_plain(
                        &crate::svg_generator::hover_messages::state_inactive_arm_unlit(
                            arm, crate::svg_generator::hover_messages::ArmKind::Conditional)), rv_attrs::BRANCH_LINE),
                    None => (title, kind),
                };
                strokes.push(((x1, y1 as f64), (x2, y2 as f64)));
                let line = VerticalLineData {
                    line_class: String::new(), hash, x1, x2, y1, y2,
                    title, opacity: 1.0, dasharray: "none".to_owned(),
                    rv: if trunk_skip {
                        let rv = Rv::new(kind).state(&shown_part).var_for(*rap.hash(), rap.name(), &rctx.column_ids).rows(r1, r2).identity(&span_ident);
                        format!(" data-hash=\"{hash}\" data-rv-leg=\"{leg}\"{}{mark}{claim_attr}", rv.attrs())
                    } else { format!(" data-rv-leg=\"{lane}\"{}{mark}{claim_attr}", rv_in(&shown_part, None)) },
                };
                if lane.is_empty() {
                    trunk_lines.push((shown_part, line, (p, q), (r1, r2), kind, (span.sites.from, span.sites.to)));
                } else {
                    arm_segments.entry(lane.clone()).or_default().push(PendingArmSeg {
                        seg: layout::BranchSeg {
                            paint_only: false,
                            p1: (x1, y1 as f64), p2: (x2, y2 as f64), state: shown_part, title: line.title,
                            inactive_arm: skipped.map(str::to_owned), own_row: false, rows: (r1, r2), provenance: format!(" data-rv-leg=\"{leg}\"{span_ident}{mark}{claim_attr}"),
                        },
                        is_jump: false,
                        sites: (span.sites.from, span.sites.to),
                    });
                }
            }
            drawn_spans.entry(lane.clone()).or_default().push((p, q));
            if lane.is_empty() && rap.is_ref() {
                // A staged reference can already have a value on one
                // arm. Keep those waiting strokes, but start the bracket
                // with the first live stroke at the end of the let.
                if crate::text_oracle::v2::enabled() && place.boundaries.iter().any(|b| {
                    b.staged.is_some_and(|sb| b.row <= p && p < sb.row && q <= sb.row)
                }) {
                    continue;
                }
                trunk_runs.push((r1, y1, r2, y2, shown_state.clone(), p..q, span.sites.clone()));
            }
        }
    }
}

/// Stage 2i: pushes the column's cell check, draws arm-entry slants for fork-row
/// dots, exit stop bars, and staged-fork entry strokes.
fn draw_column_entry_and_exit_slants(
    cc: &ColCtx<'_>,
    rs: &mut RenderState<'_>,
    cs: &mut ColState<'_>,
    anchors: &SiteLayout,
) {
    let hash = cc.hash;
    let data = cc.data;
    let body = cc.body;
    let place = cc.place;
    let rap = cc.rap;
    let plan = cc.plan;
    let forked = &cc.forked;
    let recording = cc.recording;
    let body_ix = cc.body_ix;
    let y_of = |line: usize| rs.display.get(&ModelRow(line)).map(|&SvgRow(row)| (row, get_y_axis_pos(row)));
    let vd = rs.vd;
    let body_cols = &rs.body_cols;
    let output = &mut *rs.output;
    let plan_only = rs.plan_only;
    let rctx = &mut *rs.rctx;
    let mut bottom = rs.bottom;
    let painted = &mut rs.painted;
    let strokes = &mut rs.strokes;
    let pending_strokes = &mut rs.pending_strokes;
    let at = &cs.at;
    let cell_check = &mut cs.cell_check;
    let fork_slanted = &mut cs.fork_slanted;
    let drawn_spans = &mut cs.drawn_spans;
    let arm_segments = &mut cs.arm_segments;
    let staged_forks = &cs.staged_forks[..];
    let lane_of_cell = |leg: &Leg, row: usize| cc.lane_at(leg, row);
    if let Some(check) = cell_check.take() { rctx.contract.push_cell_check(check); }
    // An arm with a dot on its fork row (a loan that ends on the switch
    // edge, ArmEntry) is entered in the branch's fork cell: the slant from
    // the fork to the top of the arm's lane, where that dot sits, when
    // the arm's own strokes don't start there.
    let mut entry_slants: BTreeSet<Leg> = BTreeSet::new();
    for (lane, row) in at.keys() {
        let Some(lane_plan) = place.plan.lanes.get(lane) else { continue };
        let Some(arm) = &lane_plan.arm else { continue };
        let Some(branch) = plan.get(&arm.branch) else { continue };
        // (geo9: an exit stub leaves on its own exit's row,
        // `PlaceArm::stub_row`.)
        let arm_plan = branch.arms.iter().find(|a| a.index == arm.index);
        let stub_row = arm_plan.and_then(|a| a.stub_row);
        if stub_row.or(branch.fork) != Some(*row) || fork_slanted.contains(lane) { continue; }
        // (What the slant carries: the route into this exact arm before
        // its first effect, else the branch's fork cell. A condition can
        // change the place after the fork's incoming snapshot, notably a
        // let-chain: on the switch edge that change has happened (y2).
        // The slant's state and its title come from this one cell.)
        let arm_entry = arm_plan.and_then(|a| a.entry.as_ref());
        // (Drawn where the place enters the branch with a value. Where
        // the condition moved it before this arm's switch edge, the
        // slant's title says so and its stroke keeps the fork cell's
        // style, as before: a follow-up is a moved-state slant style.)
        let Some(fork_cell) = branch.fork_cell.clone().filter(has_value) else { continue };
        let entry = arm_entry.cloned().filter(has_value).unwrap_or(fork_cell);
        // (geo7a2: an exit's stub takes the style of the stroke it
        // leaves, a lent line's dotted one included.)
        // (geo8: but where the line going on below an exit's row holds the
        // value in another way than the one arriving there, `maybe` below
        // `own` (a `while let` body's `d = …; return;`, the line below
        // drawing the loop's exit path), the stub leaves a slant above the
        // row, from the stroke arriving there: the exit's path leaves in
        // that state.)
        let entry = if crate::facts::draw_model::cells::stub_fork(branch.why) {
            let spans = place.plan.lanes.get(lane_plan.parent.as_ref().unwrap_or(&Leg::default())).map(|l| &l.spans[..]).unwrap_or_default();
            let leaving = spans.iter().find(|sp| !sp.jump && sp.from <= *row && *row < sp.to);
            let arriving = spans.iter().find(|sp| !sp.jump && sp.from < *row && *row <= sp.to)
                .filter(|_| branch.why == crate::facts::draw_model::cells::EXIT_FORK);
            match (arriving, leaving) {
                (Some(a), Some(l)) if a.state.init != l.state.init => a.state.clone(),
                (_, Some(l)) => l.state.clone(),
                _ => entry,
            }
        } else { entry };
        let (Some((r1, _)), Some(y1), Some(&y2)) = (y_of(*row), anchors.fork_y(lane, &arm.branch), anchors.top.get(lane)) else { continue };
        let parent = lane_plan.parent.clone().unwrap_or_default();
        let (px, x) = (cc.fork_x(anchors, &parent, &arm.branch), anchors.x_of(lane));
        let label = body.arm_labels.get(&arm.branch).and_then(|l| l.get(arm.index).cloned());
        let kind_of_arm = arm_kind(body, Some(arm.branch));
        let staged = place.boundaries.iter().any(|o| o.staged.is_some_and(|sb| o.row <= *row && *row < sb.row));
        // (lv1: an owner's slant into a labelled arm is drawn and titled in
        // the state the loans live on that path leave it in, as the fork
        // slant's is.)
        // (lv3: an exit's stub leaves in the state its exit's own path
        // enters the exit with, `exit_departure`: the line it leaves less
        // every loan rustc keeps only on the path that goes on (`if d {
        // return; }` after `let q = &b;` with q used only below; `let
        // Some(ref x) = t else { return };`, whose pattern lends t only on
        // the matching path). Its loans only: the moved or maybe state is
        // the line's, geo8.)
        let stub = crate::facts::draw_model::cells::stub_fork(branch.why);
        let slant_state = if stub {
            match exit_departure(place, lane, *row).filter(has_value).filter(|_| !staged && !rap.is_ref()) {
                Some(d) => Permission { shared: d.shared, mutable: d.mutable, reserved: d.reserved, ..entry.clone() },
                None => entry.clone(),
            }
        } else if label.is_some() && !staged && !rap.is_ref() && arm_entry.is_none_or(|state| !matches!(state.init, crate::facts::table::Init::Moved | crate::facts::table::Init::Unassigned)) {
            slant_permission(body, &vd.state_table, place, lane, *row..*row, &entry)
        } else { entry.clone() };
        let lv1 = slant_state != entry;
        // A pattern may already have taken the payload when ? returns.
        // The approach to the move may share this row. Only the arm
        // which actually leaves uses the exit's partial-owner state.
        let residual = (|| {
            if !crate::text_oracle::v2::enabled() || staged || rap.is_ref()
                || !slant_state.partial || arm_plan?.exit_row() != Some(*row)
            {
                return None;
            }
            let before = exit_departure(place, lane, *row)?;
            let typed = &body.model.sites.places[place.place_ix.0 as usize].typed;
            let pattern_only = before.init == crate::facts::table::Init::Partly
                && matches!(typed.as_slice(), [p] if body.flow.array_pattern_moves(p));
            if !before.partial || !(pattern_only || cc.empty_box(vd, &before) || partly_holds_no_resource(body, &vd.state_table, place, lane,
                *row, &before, &lane_of_cell, None, false, false, true))
            {
                return None;
            }
            // A drop later in cleanup can share the same dot. Bind the
            // shoulder to the residual itself for the access proof.
            let mut ends = place.boundaries.iter().filter(|b| {
                b.row == *row && b.structure == "fn_exit" && cc.lane_at(&b.leg, b.row) == *lane
                    && b.route.as_ref().is_some_and(|r| r.leaves_fn
                        && r.kind == Some(crate::facts::draw_model::ExitKind::Try))
            }).flat_map(|b| b.sites.iter().copied());
            let site = ends.next()?;
            ends.next().is_none().then_some(site)
        })();
        let shown_state = if residual.is_some() || (cc.exit_stub(lane) && cc.empty_box(vd, &slant_state)) {
            State::FullPrivilege { s: LineState::Uninit }
        } else { state_of(rap, &slant_state) };
        // (S2: a branch inside a staged `let` initializer: the binding
        // doesn't exist yet, so the slant says what the arm's value is,
        // never that the binding owns it.)
        let staged = staged
            .then(|| stroke_title(body, vd, &body_cols, place, rap, lane, *row, &entry, &shown_state, &lane_of_cell, None, false, false, *row));
        let title = if let Some(staged) = staged {
            match label.as_deref() {
                Some(label) => crate::svg_generator::svg_frontend::statement::then_sentence(&crate::svg_generator::hover_messages::state_arm_split(label, kind_of_arm), &staged),
                None => staged,
            }
        } else { label.as_deref().map_or_else(
            || arm_entry.filter(|state| !rap.is_ref() && matches!(state.init, crate::facts::table::Init::Moved | crate::facts::table::Init::Unassigned)).map_or_else(
                || stroke_title(body, vd, &body_cols, place, rap, &parent, *row, &entry, &shown_state, &lane_of_cell, None, false, false, *row),
                |state| fallback_permission_title(rap, state),
            ),
            |label| {
                let path = crate::svg_generator::hover_messages::state_arm_split(label, kind_of_arm);
                // (sk1: a reference's slant says what its stroke says, with
                // what the fork's reference refers to where the arm has no
                // contents of its own yet.)
                if rap.is_ref() {
                    let own = stroke_title(body, vd, &body_cols, place, rap, lane, *row, &entry, &shown_state, &lane_of_cell, None, false, false, *row);
                    // (fubatch4 item 1, sibling: the arm "has no contents of
                    // its own" only where `stroke_title` found no referent for
                    // it either: its span cell's contents, `span_lenders`, then
                    // its rows'. A condition that assigns `r = &s` before it
                    // turns out true gives the arm's span cell `&s`; inside a
                    // loop the fork row's own lane can refer to s or t, which
                    // the arm, entered only after that store, never does.)
                    let at_fork = span_lenders(body, &vd.state_table, place, rap, lane, *row, &entry)
                        .or_else(|| reference_lenders_over(body, &vd.state_table, place, rap, lane, *row..*row + 1, &body_cols)).is_none()
                        .then(|| reference_lenders_over(body, &vd.state_table, place, rap, &parent, *row..*row + 1, &body_cols)).flatten();
                    return match at_fork {
                        Some(ls) => {
                            let lender = if exposed_rows(body,place,lane,*row..*row+1) {
                                uncertain_lender(rap, &ls)
                            } else { titles::reference_lender_title(rap, &ls) };
                            if own.contains(&lender) { crate::svg_generator::svg_frontend::statement::then_sentence(&path, &own) }
                            else { crate::svg_generator::svg_frontend::statement::then_sentence(&path, &format!("{}. {}", own.trim_end_matches('.'), crate::svg_generator::svg_frontend::statement::upper_first_plain(&lender))) }
                        }
                        None => crate::svg_generator::svg_frontend::statement::then_sentence(&path, &own),
                    };
                }
                let path = match arm_entry {
                    Some(_) if lv1 => crate::svg_generator::svg_frontend::statement::then_sentence(&path, &connector_title(body, &vd.state_table, place, rap, lane, *row..*row, &slant_state, true)),
                    Some(state) => crate::svg_generator::svg_frontend::statement::then_sentence(&path,
                        &explain_vague(body, &vd.state_table, place, rap, lane, *row, *row, state, connector_title(body, &vd.state_table, place, rap, lane, *row..*row, state, true))),
                    None => path,
                };
                // (The cell after the fork row alone, as the slant's own.)
                with_slant_loans(body, &vd.state_table, &body_cols, place, rap, lane, *row..*row, &entry, path)
            },
        ) };
        strokes.push(((px, y1 as f64), (x, y2 as f64)));
        let mark = stroke_mark(recording, body_ix, hash, lane, *row, *row, if lv1 { Some(&slant_state) } else { arm_entry.or(Some(&entry)) }, None);
        // (From the branch's fork to the arm's dot on the fork row.)
        let fork_site = body.model.sites.find(place.place_ix, SiteOrigin::Control { branch: Some(arm.branch.clone()), role: "fork", point: None },
            &crate::facts::draw_model::sites::Route { raw: Vec::new(), drawn: Leg::default() });
        let to = residual.or_else(|| at.get(&(lane.clone(), *row)).and_then(|e| e.identity.sites.first().copied()));
        let ident = span_identity(body_ix, &crate::facts::draw_model::SpanSites { from: fork_site, to, through: Vec::new(), rules: vec!["fork_cell"] });
        arm_segments.entry(lane.clone()).or_default().push(PendingArmSeg {
            seg: layout::BranchSeg {
                paint_only: false,
                p1: (px, y1 as f64), p2: (x, y2 as f64), state: shown_state, title,
                inactive_arm: None, own_row: false, rows: (r1, r1), provenance: format!(" data-rv-leg=\"{lane}\" data-rv-incoming=\"true\"{ident}{mark}"),
            },
            is_jump: false,
            sites: (fork_site, to),
        });
        entry_slants.insert(lane.clone());
    }
    // The further ways into an edge fork's stub, `PlaceArm::entries`: each a
    // slant from the line that goes on to the stub, in the stub's state.
    for (key, branch) in plan {
        let parent = branch.lane.clone().unwrap_or_default();
        for arm in &branch.arms {
            let lane = arm_lane(&parent, key, arm.index);
            for &row in &arm.entries {
                let Some((r, y)) = y_of(row) else { continue };
                let (from, to) = ((anchors.x_of(&parent), y as f64), (anchors.x_of(&lane), (y + SLANT) as f64));
                let Some(state) = arm_segments.get(&lane).and_then(|pieces| pieces.iter().map(|p| &p.seg)
                    .find(|s| s.p1.0 == to.0 && s.p2.0 == to.0 && s.p1.1 <= to.1 && to.1 <= s.p2.1)).map(|s| s.state.clone()) else { continue };
                strokes.push((from, to));
                arm_segments.entry(lane.clone()).or_default().push(break_routes::ink(from, to, state, (r, r)));
            }
        }
    }
    // A forked arm whose path leaves (`return`, `break`, `?`) ends at its
    // exit row. Where nothing is said there (a `break` the place lives
    // on past), a stop bar marks that this arm never reaches the join.
    let mut exits_at: BTreeMap<Leg, usize> = BTreeMap::new();
    for b in place.boundaries.iter().filter(|b| b.structure == "fn_exit") {
        let lane = cc.lane_at(&b.leg, b.row);
        if lane.is_empty() || b.leg.0.last() != lane.0.last() { continue; }
        let exit = exits_at.entry(lane).or_insert(b.row);
        *exit = (*exit).min(b.row);
    }
    // (And an arm that leaves through a `continue` or `break` written in
    // it, whose exit path's drops the model draws on the exit's row.
    // Not an arm another of whose paths reaches the join, a `?`'s
    // Continue path: the exit is the leaving path's, not the arm's.)
    // (D41: and an arm that leaves through a panic the student wrote,
    // `_ => unreachable!()`, with no exit keyword: where its path first
    // ends. Where the place has no stroke on that arm, the value a
    // `let` gets from its arms, the bar is the arm's only mark: the arm
    // runs, and never gives the place a value.)
    let mut bare_exits: BTreeSet<Leg> = BTreeSet::new();
    for (key, branch) in plan.iter().filter(|(key, _)| forked.contains(key)) {
        for arm in branch.arms.iter().filter(|a| a.leaves_branch()) {
            let lane = arm_lane(branch.lane.as_ref().unwrap_or(&Leg::default()), key, arm.index);
            if cc.exits_on_another_lane(key, Some(arm.index)).contains(&true) { continue; }
            let Some(row) = arm.exits.iter().min().or_else(|| arm.leaves.iter().min()).copied() else { continue };
            if arm.exits.is_empty() && drawn_spans.get(&lane).is_none_or(|spans| spans.is_empty()) { bare_exits.insert(lane.clone()); }
            let exit = exits_at.entry(lane).or_insert(row);
            *exit = (*exit).min(row);
        }
    }
    let mut restated_stops: Vec<((Leg, usize), String)> = Vec::new();
    for (lane, &row) in &exits_at {
        // (txfix17: an arm the place's line divides at only because a
        // `break` in it leaves the loop the place is declared in
        // (`PlaceModel::left_arms`, geo10) ends on that `break`'s mark:
        // the mark says what the stop bar would have.)
        let left_arm = lane.0.last().is_some_and(|arm| place.left_arms.contains(arm));
        if at.contains_key(&(lane.clone(), row)) && !left_arm { continue; }
        // (geo7d: not where the arm's line goes on from the exit, a
        // `break`'s path to the loop's end where the exits meet, geoM.)
        if drawn_spans.get(lane).is_some_and(|spans| spans.iter().any(|&(p, q)| p == row && q > row)) { continue; }
        if !bare_exits.contains(lane) && !drawn_spans.get(lane).is_some_and(|spans| spans.iter().any(|&(_, q)| q == row)) { continue; }
        // (An arm that leaves through a panic, `unreachable!()`: it panics.)
        let other = body.exits.get(&row).is_none_or(|e| e.is_empty()) && !(bare_exits.contains(lane) && body.panic_rows.contains(&row));
        let title = crate::svg_generator::hover_messages::branch_never_reaches_merge(other);
        if at.contains_key(&(lane.clone(), row)) {
            restated_stops.push(((lane.clone(), row), title));
            continue;
        }
        let Some((r, y)) = y_of(row) else { continue };
        let y = anchors.on_lane(lane, y);
        if !plan_only {
            let entry = ensure_owner_entry(output, if data.is_struct_group { data.owner as i64 } else { -1 });
            let panel = if data.is_struct_group && data.is_member { &mut entry.1 } else { &mut entry.0 };
            // (Its identity: the path ends the arm leaves by, on this row.)
            let mut identity = MarkIdentity::default();
            for b in place.boundaries.iter().filter(|b| b.structure == "fn_exit" && b.row == row && cc.lane_at(&b.leg, b.row) == *lane) {
                for s in &b.sites { identity.site(*s); }
            }
            if identity.sites.is_empty() { identity.origin("arm_exit"); }
            if recording || crate::text_oracle::v2::enabled() { identity.marks.push(contract::MarkHandle::Stop { body: body_ix, hash }.token()); }
            panel.dots.push_str(&render_stop_bar(rap.name(), hash, r, anchors.x_of(lane), y as f64, &title, &identity.attrs(body_ix), &rctx.column_ids));
        }
        painted.bars.push((anchors.x_of(lane), y as f64));
        bottom = bottom.max(y);
    }
    // D59: the staged fork's legs (`staged_forks`): from its mark to each
    // arm's first mark, or to the stop bar of an arm that leaves.
    for (_, parent, fork, when, arms) in staged_forks {
        let Some((r1, fork_y)) = y_of(*fork) else { continue };
        let (px, py) = (anchors.x_of(parent), anchors.on_lane(parent, fork_y));
        for (lane, leaves) in arms {
            let first = at.keys().filter(|(l, r)| l == lane && r > fork).map(|(_, r)| *r).min();
            let target = match (first, exits_at.get(lane)) {
                (Some(r), _) => Some((r, true)),
                (None, Some(&r)) if *leaves => Some((r, false)),
                _ => None,
            };
            let Some((to, dot)) = target else { continue };
            let Some((r2, to_y)) = y_of(to) else { continue };
            let (x, y) = (anchors.x_of(lane), anchors.on_lane(lane, to_y));
            // (As an arm's entry slant: out of the mark to the arm's x
            // within `SLANT`, then down the arm's column, to its first
            // mark or its stop bar.)
            let shown = State::FullPrivilege { s: LineState::Uninit };
            let title = crate::svg_generator::hover_messages::staged_fork_leg(rap.name(), when.as_deref(), *leaves && !dot);
            let bend = if x == px { py } else { py + SLANT };
            let mut pieces = Vec::new();
            if x != px { pieces.push((px, py, x, bend)); }
            pieces.push((x, bend, x, y));
            for (x1, y1, x2, y2) in pieces.into_iter().filter(|p| p.3 > p.1) {
                strokes.push(((x1, y1 as f64), (x2, y2 as f64)));
                let rv = Rv::new(rv_attrs::LINE).state(&shown).var_for(*rap.hash(), rap.name(), &rctx.column_ids).rows(r1, r2).attrs();
                let line = VerticalLineData { line_class: String::new(), hash, x1, x2, y1, y2, title: title.clone(),
                    opacity: 1.0, dasharray: "none".to_owned(), rv: format!(" data-rv-leg=\"{lane}\" data-rv-prep=\"true\"{rv}") };
                let (owner_key, is_member) = line_panel_key(rap, data);
                pending_strokes.push(PendingStroke::Line(PendingLine {
                    owner_key, is_member, hash, rap: rap.clone(), data: data.clone(), state: shown.clone(),
                    line, display_rows: (r1, r2), is_jump: false, kind: rv_attrs::LINE, sites: (None, None),
                }));
            }
            bottom = bottom.max(y);
        }
    }
    // The inactive stretches of each arm of a forked branch: between
    // the fork and the join, beside another arm's code (outside the
    // arm's own rows, and the branches nested in it, whose lanes own
    // their rows), where the arm's own strokes don't run, its column
    // is drawn dashed (the default's inactive arm segment). Before
    // the arm's own rows it holds what it enters the arm with, after
    // them what it leaves the arm with (nothing, where the arm moved
    // the value out or never gave it one).
    cs.entry_slants = entry_slants;
    for (key, title) in restated_stops {
        if let Some(entry) = cs.at.get_mut(&key) { entry.add_line(title, None); }
    }
    cs.exits_at = exits_at;
    rs.bottom = bottom;
}

// A successful let-else can continue on its own lane until the end of
// a loop body. Once past the else block the lane no longer skips code.
// The run planner can omit the last interval of a reference after its
// last use. Recover that interval only from adjacent observations of
// the same value on the selected leg, with both real endpoint sites.
fn after_let_else(
    cc: &ColCtx<'_>,
    key: &crate::facts::draw_model::BranchId,
    arm: &crate::facts::draw_model::PlaceArm,
    p: usize,
    q: usize,
) -> Option<(Permission, SiteId, SiteId)> {
    if !crate::text_oracle::v2::enabled() || arm.index != 1 || !arm.observed
        || !cc.body.let_else_branches.contains(key)
    {
        return None;
    }
    let [leg] = arm.legs.as_slice() else { return None };
    let (_, end) = cc.plan.get(key)?.arms.iter().find(|a| a.index == 0)?.rows?;
    if p < end || q <= p {
        return None;
    }
    let mut pairs = cc.place.observations.get(leg)?.windows(2)
        .filter(|pair| pair[0].row == p && pair[1].row == q);
    let [start, stop] = pairs.next()? else { return None };
    let state = start.state.as_ref()?;
    if pairs.next().is_some() || start.at.is_none() || stop.at.is_none()
        || !state.init.has_value() || state.reference_live != Some(false)
        || stop.state.as_ref() != Some(state)
        || !cc.place.legs.get(leg)?.iter().any(|span|
            span.from <= p && q <= span.to && span.state == *state)
    {
        return None;
    }
    Some((state.clone(), start.site, stop.site))
}

mod continuations;
mod break_routes;
mod break_tracks;
mod fork_paths;
#[path = "late_else.rs"]
mod late_else;
#[path = "decision_paths.rs"]
mod decision_paths;
#[path = "skipped_moves.rs"]
mod skipped_moves;

/// Stage 2j: draws fork/join geometry (slanted arms, inactive arm segments,
/// branch-join connectors, and stop bars) for every forked branch of the column.
fn draw_column_fork_and_join_geometry(
    cc: &ColCtx<'_>,
    rs: &mut RenderState<'_>,
    cs: &mut ColState<'_>,
    anchors: &SiteLayout,
) {
    let hash = cc.hash;
    let body = cc.body;
    let place = cc.place;
    let rap = cc.rap;
    let plan = cc.plan;
    let forked = &cc.forked;
    let recording = cc.recording;
    let body_ix = cc.body_ix;
    let y_of = |line: usize| rs.display.get(&ModelRow(line)).map(|&SvgRow(row)| (row, get_y_axis_pos(row)));
    let mut bottom = rs.bottom;
    let strokes = &mut rs.strokes;
    let at = &cs.at;
    let drawn_spans = &cs.drawn_spans;
    let arm_segments = &mut cs.arm_segments;
    let entry_slants = &cs.entry_slants;
    let exits_at = &cs.exits_at;
    let ends_at = |at: &BTreeMap<(Leg, usize), DotEntry>, lane: &Leg, row: usize| cc.ends_at(at, lane, row);
    for key in forked {
        let branch = &plan[*key];
        // (A branch whose arms all leave has no join: its region ends
        // with its arms' rows.)
        let end = branch.join.or_else(|| branch.arms.iter().filter_map(|a| a.rows.map(|(_, hi)| hi)).max());
        let (Some(fork), Some(join)) = (branch.fork, end) else { continue };
        let Some(&fork_y) = anchors.fork.get(*key) else { continue };
        let join_y = anchors.join.get(*key).copied();
        let parent = branch.lane.clone().unwrap_or_default();
        let parent_x = anchors.x_of(&parent);
        let labels = body.arm_labels.get(*key).cloned().unwrap_or_default();
        for arm in &branch.arms {
            let lane = arm_lane(&parent, key, arm.index);
            let x = anchors.x_of(&lane);
            if let Some((_,_,after))=assertions::returning(cc,key).filter(|&(a,b,_)|arm.index==1 && a==b) {
                if !drawn_spans.get(&parent).is_some_and(|v|v.iter().any(|&(a,b)|a<=fork && after<=b)) {
                    if let (Some(state),Some((start,_)),Some((end,y)))=(&branch.fork_cell,y_of(fork),y_of(after)) {
                        let p1=(parent_x,fork_y as f64);
                        let p2=(parent_x,y as f64);
                        strokes.push((p1,p2));
                        arm_segments.entry(lane.clone()).or_default().push(PendingArmSeg {
                            seg:layout::BranchSeg {paint_only:true,p1,p2,state:state_of(rap,state),
                                title:String::new(),inactive_arm:None,own_row:true,rows:(start,end),
                                provenance:format!(" data-rv-leg=\"{lane}\"")},
                            is_jump:false,sites:(None,None),
                        });
                    }
                }
            }
            let drawn = drawn_spans.get(&lane).cloned().unwrap_or_default();
            let mut covered = drawn.clone();
            // (An arm no path runs, `if true`'s `else`, runs none of its
            // rows: it is inactive throughout.)
            let rows = arm.rows.filter(|_| arm.observed);
            covered.extend(rows.map(|(lo, hi)| (lo.max(fork), hi.min(join))).filter(|(lo, hi)| lo < hi));
            covered.extend(dividing(plan, &lane).into_iter().filter_map(|(_, n)| Some((n.fork?, n.join?))));
            // If every nested arm jumps to this loop exit, their slants
            // cover the rest of the body. No inactive straight continuation.
            covered.extend(dividing(plan, &lane).into_iter().filter_map(|(_, n)| {
                let leaves = !n.arms.is_empty() && n.arms.iter().all(|a| a.breaks_past(join));
                (leaves && n.join.is_none()).then_some((n.fork?, join))
            }));
            covered.sort_unstable();
            let mut gaps = Vec::new();
            let mut at_row = fork;
            for (p, q) in covered.iter().copied().filter(|&(_, q)| q > fork) {
                if p > at_row { gaps.push((at_row, p.min(join))); }
                at_row = at_row.max(q);
            }
            if at_row < join { gaps.push((at_row, join)); }
            // (An arm that leaves never reaches the join: nothing is
            // drawn for it past its own last stroke; its line ends at
            // its last dot or at its exit's stop bar.)
            // (sp4, D3a: or, with no stroke of its own, past its exit's row:
            // a `?` in a `try` block, whose path drops the place at the
            // exit, has no "owner" line from the `?` down to where MIR's
            // cleanup for it sits, the block's end.)
            if let Some(&exit_row) = exits_at.get(&lane) {
                if let Some(done) = drawn.iter().map(|&(_, q)| q).filter(|&q| q > fork).max().or(Some(exit_row)) {
                    gaps.retain(|&(from, _)| from < done);
                    // (Nor from above it on to the join: a `let … else { continue; }`
                    // the reference isn't used in.)
                    if crate::text_oracle::v2::enabled() && drawn.is_empty() {
                        gaps.iter_mut().filter(|(_, to)| *to > exit_row).for_each(|(_, to)| *to = exit_row);
                    }
                }
            }
            // Where the arm's own rows are: HIR's, else its strokes'.
            // (sp4, D3a: an arm with no HIR rows, a `while` body's, runs the
            // rows its own legs are observed on between the fork and the
            // join, drawn or not: `drop(w)` there leaves w with no stroke,
            // and padding those rows in the entry state said "w is the
            // owner" over the move. Only a loop test's arms: an `if`'s
            // implicit `else` has no rows of its own, though its legs may be
            // observed inside the `if` body's rows (`if false { for x in v
            // { .. } }`'s skipping path).)
            let observed = || {
                if !branch.loop_test { return None; }
                let rows: Vec<usize> = arm.legs.iter().filter_map(|l| place.observations.get(l)).flatten()
                    .map(|o| o.row).filter(|&r| r > fork && r < join).collect();
                Some((*rows.iter().min()?, *rows.iter().max()?))
            };
            let own = rows.or_else(observed).or_else(|| Some((drawn.iter().map(|&(p, _)| p).min()?, drawn.iter().map(|&(_, q)| q).max()?)));
            let entry = inactive_entry(place, branch, arm);
            // (Where the table has no cell on the arm's edge into the
            // join, the model's run along that edge says what it holds,
            // task B2's `exit`.)
            // (txfix16 C047: an arm whose written exits are all `break`s
            // out of its loop, `rejoins`, reaches the loop's exit join by
            // them: past its own rows its path is the break's, in the state
            // its last stroke draws (`s = String::new(); break;` holds s),
            // not the join's, which merges the path that skips the body.)
            let broke = arm.rejoins.then(|| own.and_then(|(_, hi)| place.plan.lanes.get(&lane)
                .and_then(|l| l.spans.iter().filter(|sp| sp.to == hi).max_by_key(|sp| sp.from)).map(|sp| sp.state.clone()))).flatten();
            let exit = broke.or_else(|| arm.exit.clone().filter(has_value)).or_else(|| place.plan.lanes.get(&lane)
                .and_then(|l| l.spans.iter().rfind(|sp| sp.sites.rules.contains(&"exit"))).map(|sp| sp.state.clone()).filter(has_value));
            // A loop-ending match can restore the value on more than
            // one arm. Only those arms feed the pre-latch piece. Bridge
            // the skipped siblings if the arm and the latch agree.
            let pass_exit = (|| {
                if !crate::text_oracle::v2::enabled() || exit.is_some() {
                    return None;
                }
                let latch = arm.latch_row?;
                let (_, end) = own?;
                let last = place.plan.lanes.get(&lane)?.spans.iter().find(|s| s.to == end && !s.jump)?;
                let pass = place.plan.lanes.get(&parent)?.spans.iter().find(|s| s.from == join)?
                    .before_latch.as_deref()?;
                (end < join && pass.0 == latch && pass.1 == last.state && has_value(&last.state))
                    .then(|| last.state.clone())
            })();
            let exit = exit.or_else(|| pass_exit.clone());
            let label = labels.get(arm.index).cloned().unwrap_or_default();
            // (A stretch around the arm's own rows, a one-row arm's:
            // before them, and after.)
            // (sp4, D3a: an arm that acts on the place before its own rows,
            // on the fork row, `let Some(x) = o else { continue; }` moving
            // o's payload: the stretch up to them is in the state the arm
            // leaves that effect in, not the entry state; or, where that
            // holds nothing, it stops at the effect.)
            let entry_before = |lo: usize| -> (usize, Option<Permission>) {
                let acted = place.boundaries.iter().filter(|b| arm.legs.contains(&b.leg) && b.row >= fork && b.row < lo && !b.effects.is_empty())
                    .map(|b| b.row).min();
                let Some(acted) = acted else { return (lo, entry.clone()) };
                let after = arm.legs.iter().filter_map(|l| place.observations.get(l))
                    .filter_map(|ps| ps.iter().rfind(|o| o.row < lo)).max_by_key(|o| o.row).and_then(|o| o.state.clone());
                match after.filter(has_value) { Some(st) => (lo, Some(st)), None => (acted, entry.clone()) }
            };
            let stretches: Vec<(usize, usize, Option<Permission>)> = gaps.into_iter().flat_map(|(p, q)| match own {
                Some((lo, hi)) => { let (to, st) = entry_before(lo); vec![(p, q.min(to), st), (p.max(hi), q, exit.clone())] }
                // (An arm with no rows of its own, an implicit `else`:
                // past its edge's effects, at its top.)
                None => vec![(p, q, arm.entry.clone().filter(has_value).or_else(|| entry.clone()))],
            }).filter(|(p, q, _)| p < q).collect();
            // geoR (M2): inactive padding starts and ends only at a
            // registered port: the branch's fork or join, or the arm's
            // own stroke or dot on that row. Nothing is padded past a
            // dot that ends the place on the arm's path (its drop, its
            // scope end): the place has no value there.
            // (#2029: nor past a move out on the arm after which no path
            // of the arm holds the place: a scrutinee temporary whose
            // payload the arm's pattern took, leaving nothing to drop.
            // The arm runs those rows; its line ended at the move.)
            let empties_at = |r: usize| at.get(&(lane.clone(), r)).filter(|e| e.events.contains(&"move")).is_some_and(|e| {
                let after: Vec<&crate::facts::draw_model::Observation> = arm.legs.iter()
                    .filter_map(|l| place.observations.get(l)).flatten()
                    .filter(|o| o.row != r && match (e.at.is_empty(), body.model.observation_pos(o)) {
                        (false, Some(op)) => e.at.iter().any(|&at_loc| body.model.exec_order.strictly_acyclic_reaches(at_loc, op)),
                        _ => o.row > r,
                    }).collect();
                !after.is_empty() && after.iter().all(|o| o.state.as_ref().is_none_or(|s| !has_value(s)))
            });
            let ended_at = (fork..=join).find(|&r| ends_at(&at, &lane, r) || empties_at(r));
            // (Or another such stretch of the arm's that it meets: kept
            // until every one left reaches ports at both ends.)
            let mut kept: Vec<(usize, usize, Option<Permission>)> = stretches.into_iter()
                .filter(|(p, _, state)| state.is_some() && ended_at.is_none_or(|e| *p < e)).collect();
            loop {
                let port = |r: usize, start: bool, kept: &[(usize, usize, Option<Permission>)]| at.contains_key(&(lane.clone(), r))
                    || drawn.iter().any(|&(a, b)| if start { b == r } else { a == r })
                    || kept.iter().any(|&(a, b, _)| if start { b == r } else { a == r });
                let before = kept.len();
                let snapshot = kept.clone();
                kept.retain(|(p, q, _)| {
                    let ok = (*p == fork || port(*p, true, &snapshot)) && (*q == join || port(*q, false, &snapshot));
                    if !ok && std::env::var_os("RV3_UNDRAWN_END").is_some() {
                        eprintln!("RV3_UNDRAWN_END\t{}\t{}\t{lane}\t{p}..{q}\tinactive_stretch", body.model.function, rap.name());
                    }
                    ok
                });
                if kept.len() == before { break; }
            }
            for (p0, q0, state0) in kept.iter().cloned() {
                let Some(state0) = state0 else { continue };
                if crate::text_oracle::v2::enabled() && arm.index == 0 && own.is_none()
                    && p0 == fork && q0 == join && drawn.is_empty()
                {
                    if let Some(edge) = departures::entered_body(cc, anchors, at, key, &state0, &y_of) {
                        strokes.push((edge.seg.p1, edge.seg.p2));
                        arm_segments.entry(lane.clone()).or_default().push(edge);
                        continue;
                    }
                }
                // An arm can end this reference as soon as it is entered.
                // Keep its incoming stroke to that dot. With neither a
                // later port nor a join, a bypass would lead nowhere.
                if p0 == fork && q0 == join && cs.retired_joins.contains(*key)
                    && entry_slants.contains(&lane)
                    && at.get(&(lane.clone(), fork)).is_some_and(|d| d.events.contains(&"hold_end"))
                    && !at.keys().any(|(l, r)| l == &lane && fork < *r && *r <= join)
                    && drawn.is_empty()
                {
                    continue;
                }
                // (What the stretch says holds on every path drawn on it,
                // stretch of rows by stretch of rows; stretches in one
                // state are one stroke. A stretch with the arm's label
                // says no state: it stays one.)
                // - Where another lane's strokes share its track (an `if`
                //   below a loop divides on the loop's lanes, which run
                //   on past its end), it stands for that lane's path too:
                //   only what holds on both.
                // - Past the rows of an arm that runs a loop's body
                //   (`loop_test`), the arm's path goes round to the test,
                //   never on: those rows are the path that leaves the
                //   loop, in the state the sibling arm's strokes draw
                //   there (`q` after a `while` that may not have assigned
                //   it, which the borrow checker rejects a use of), else
                //   the arms' joined state. Where another lane shares the
                //   track there, the track is that lane's path.
                let spans_of = |other: &Leg, lo: usize, hi: usize| -> Vec<(usize, usize, Permission)> {
                    place.plan.lanes.get(other).into_iter().flat_map(|l| l.spans.iter())
                        .filter(|sp| sp.from < hi && sp.to > lo).map(|sp| (sp.from, sp.to, sp.state.clone())).collect()
                };
                let (shared, siblings) = if label.is_empty() {
                    let shared: Vec<(usize, usize, Permission)> = place.plan.lanes.keys()
                        .filter(|other| **other != lane && (anchors.x_of(other) - x).abs() <= 0.5)
                        .flat_map(|other| spans_of(other, p0, q0)).collect();
                    let went_round = branch.loop_test && own.is_some_and(|(_, hi)| p0 >= hi);
                    let siblings: Option<Vec<(usize, usize, Permission)>> = went_round.then(|| branch.arms.iter()
                        .filter(|a| a.index != arm.index).map(|a| arm_lane(&parent, key, a.index))
                        .filter(|other| *other != lane).flat_map(|other| spans_of(&other, p0, q0)).collect());
                    (shared, siblings)
                } else { (Vec::new(), None) };
                let merge = |states: Vec<Permission>| crate::facts::draw_model::merge_permissions(&states);
                let joined = || branch.join_cell.clone().or_else(|| merge(branch.arms.iter().filter_map(|a| a.exit.clone()).collect()));
                let mut cuts: Vec<usize> = shared.iter().chain(siblings.iter().flatten()).flat_map(|&(from, to, _)| [from, to])
                    .filter(|&r| r > p0 && r < q0).chain([p0, q0]).collect();
                cuts.sort_unstable();
                cuts.dedup();
                let covering = |spans: &[(usize, usize, Permission)], p: usize, q: usize| -> Vec<Permission> {
                    spans.iter().filter(|&&(from, to, _)| from < q && to > p).map(|(_, _, st)| st.clone()).collect()
                };
                let mut pieces: Vec<(usize, usize, Permission)> = Vec::new();
                for w in cuts.windows(2) {
                    let (p, q) = (w[0], w[1]);
                    let on_track = covering(&shared, p, q);
                    let state = match &siblings {
                        // (Past a loop body's rows: the track's own path, else
                        // the path that leaves the loop.)
                        Some(siblings) => merge(on_track).or_else(|| merge(covering(siblings, p, q))).or_else(joined)
                            .unwrap_or_else(|| state0.clone()),
                        None if on_track.is_empty() => state0.clone(),
                        None => merge([vec![state0.clone()], on_track].concat()).unwrap_or_else(|| state0.clone()),
                    };
                    match pieces.last_mut() {
                        Some(last) if last.2 == state => last.1 = q,
                        _ => pieces.push((p, q, state)),
                    }
                }
                // A pure continue has no place observation inside its
                // arm. Separate the active approach from the
                // skipped stretches on each side of the jump.
                let jump = match arm.exits.as_slice() {
                    [row] if crate::text_oracle::v2::enabled() && arm.goes_round
                        && !arm.observed && own.is_none() && p0 == fork && q0 == join
                        && fork < *row && *row < join => Some(*row),
                    _ => None,
                };
                if let (Some(row), [(p, q, state)]) = (jump, pieces.as_slice()) {
                    // Even a pure continue can be a later match arm.
                    // Skip the earlier siblings before approaching its
                    // own pattern. Code after the jump is skipped too.
                    let start = arm.rows.filter(|(first, _)| *first <= row && body.match_branches.contains(*key))
                        .and_then(|(first, _)| branch.arms.iter().filter(|a| a.index < arm.index)
                            .filter_map(|a| a.rows.map(|(_, end)| end))
                            .filter(|end| p < end && *end < first).max())
                        .unwrap_or(*p);
                    let mut path = Vec::new();
                    if *p < start { path.push((*p, start, state.clone())); }
                    path.push((start, row, state.clone()));
                    path.push((row, *q, state.clone()));
                    pieces = path;
                }
                for (p, q, state) in pieces {
                    // A while body starts on the true edge of its test.
                    // The gap into the first observed operation is part
                    // of this pass. Only the other edge skips the body.
                    let body_edge = crate::text_oracle::v2::enabled()
                        && body.model.while_tests.contains(*key) && arm.index == 0
                        && arm.observed && p == fork && own.is_some_and(|(lo, _)| lo == q)
                        && q < join;
                    // The pattern may have taken a loan or a field since
                    // the fork. Read each leg on arrival at its first
                    // operation, before any effect of that operation.
                    let incoming = body_edge.then(|| {
                        let points = arm.legs.iter().filter_map(|l| place.observations.get(l))
                            .filter_map(|leg| leg.iter().find(|o| o.row == q && o.at.is_some()))
                            .collect::<Vec<_>>();
                        let states = points.iter().map(|o| o.state.clone()).collect::<Option<Vec<_>>>()?;
                        let first = points.first()?;
                        let site = points.iter().all(|p| p.site == first.site).then_some(first.site);
                        Some((merge(states)?, site))
                    }).flatten();
                    // The first guard runs immediately after selection.
                    // A guard and its move can share a dot. A borrowed
                    // scrutinee can also release the loan at a continue.
                    let guard = crate::text_oracle::v2::enabled() && p == fork && q == fork + 1
                        && arm.index == 0 && arm.observed && arm.rows.is_some_and(|(lo, _)| lo == q)
                        && body.match_branches.contains(*key) && has_value(&state)
                        && !state.mutable && !rap.is_ref()
                        && at.get(&(lane.clone(), q)).is_some_and(|e| {
                            let borrowed = e.events.contains(&"static_lend")
                                && !state.shared
                                && (arm.entry.as_ref().is_some_and(|s| s.shared)
                                    || e.at.iter().any(|loc| body.guard_arm.get(loc) == Some(&(**key, arm.index))));
                            let released = state.shared && arm.goes_round && arm.exits.as_slice() == [q]
                                && e.events.contains(&"static_reacquire");
                            (borrowed || released) && place.boundaries.iter().any(|b| b.row == q
                                && b.effects.contains(if borrowed { &Fx::Borrow } else { &Fx::BorrowEnd })
                                && cc.lane_at(&b.leg, b.row) == lane)
                        });
                    let resumed = after_let_else(cc, key, arm, p, q);
                    let entering = guard || incoming.is_some() || resumed.is_some() || jump == Some(q);
                    let (state, destination) = incoming.unwrap_or((state, None));
                    let state = resumed.as_ref().map(|(s, ..)| s.clone()).unwrap_or(state);
                    let shown = match state_of(rap, &state) {
                        active if entering => active,
                        State::PartialPrivilege { .. } => State::PartialPrivilege { s: LineState::Gray },
                        // (Lent mutably, it isn't free beside another arm's
                        // code either, unless the lane itself goes on as free
                        // without a dot that says why.)
                        State::RevokedPrivilege if crate::text_oracle::v2::enabled() && [p, q].iter().all(|r|
                            at.contains_key(&(lane.clone(), *r)) || place.plan.lanes.get(&lane).into_iter().flat_map(|l| &l.spans)
                                .filter(|s| if *r == p { s.to == p } else { s.from == q }).all(|s| s.state.mutable)) => State::RevokedPrivilege,
                        _ => State::FullPrivilege { s: LineState::Gray },
                    };
                    let (Some((r1, y1)), Some((r2, y2))) = (y_of(p), y_of(q)) else { continue };
                    if y2 <= y1 { continue; }
                    let mark = stroke_mark(recording, body_ix, hash, &lane, p, q, Some(&state), (!entering && !label.is_empty()).then_some(label.as_str()));
                    let title = if resumed.is_some() {
                        String::new()
                    } else if label.is_empty() {
                        // The skipped arm cannot exercise a reference permission.
                        if rap.is_mutref() && rap.is_mut() && !rap.is_member() && branch.loop_test {
                            format!("This gray segment shows skipped code. {} has mutable reference type", styled_name_html(rap.name()))
                        } else {
                            let entry_state = state_of(rap, &state);
                            stroke_title(
                                body,
                                rs.vd,
                                &rs.body_cols,
                                place,
                                rap,
                                &parent,
                                fork,
                                &state,
                                &entry_state,
                                &|leg, row| cc.lane_at(leg, row),
                                None,
                                false,
                                false,
                                fork,
                            )
                        }
                    }
                        // Single mode draws no hover underlines, so the
                        // stroke never points at "the underlined code".
                        else { crate::svg_generator::hover_messages::state_inactive_arm_unlit(&label, arm_kind(body, Some(**key))) };
                    // Slanted in from the fork, out to the join, vertical on
                    // the arm's column between.
                    let top = if p == fork { anchors.top.get(&lane).copied().unwrap_or(fork_y) } else { anchors.on_lane(&lane, y1) };
                    // (Not into a join the arm's scope end on the join row
                    // ends it before.)
                    // A retired join has no continuation. The bypass
                    // still reaches the arm's own final reference dot.
                    let stops = cs.retired_joins.contains(*key) && at.contains_key(&(lane.clone(), join));
                    let to_join = join_y.filter(|_| q == join && !stops && !ends_at(&at, &lane, join));
                    let success=assertions::returning(cc,key).filter(|&(a,b,_)|arm.index==1 && p==a && q==b && top+SLANT<y2);
                    let low = if success.is_some(){y2-SLANT} else { match to_join { Some(join_y) => anchors.bottom.get(&lane).copied().unwrap_or(join_y), None => anchors.on_lane(&lane, y2) } };
                    // An outer bypass can enclose a second decision
                    // whose long returning shoulder runs through it.
                    // Keep the inactive arm on the far side of both
                    // inner arms, away from the returning shoulder.
                    let x = if crate::text_oracle::v2::enabled() && p == fork && q == join
                        && x > parent_x && to_join.is_some() && !entry_slants.contains(&lane)
                        && !at.keys().any(|(leg, _)| *leg == lane)
                        && crate::svg_generator::hover_messages::is_temporary_name(rap.name())
                    {
                        dividing(plan, &parent).into_iter().find_map(|(inner, b)| {
                            if b.fork? <= fork || b.join? != join { return None; }
                            let xs = || b.arms.iter().map(|a| anchors.x_of(&arm_lane(&parent, inner, a.index)));
                            xs().any(|u| u > x).then(|| xs().fold(parent_x, f64::min) - JUMP_DX)
                        }).unwrap_or(x)
                    } else { x };
                    let mut segments = Vec::new();
                    // (An arm entered on a dot of its own already has its
                    // entry slant, in the state it entered with.)
                    if p == fork && !entry_slants.contains(&lane) { segments.push((parent_x, fork_y, x, top)); }
                    if low > top { segments.push((x, top, x, low)); }
                    if let Some(join_y) = to_join { segments.push((x, low, parent_x, join_y)); }
                    if let Some((_,_,after))=success {
                        segments.push((x,low,parent_x,y2));
                        if !drawn_spans.get(&parent).is_some_and(|v|v.iter().any(|&(a,b)|a<=q && after<=b)) {
                            if let Some((row,y))=y_of(after) {
                                strokes.push(((parent_x,y2 as f64),(parent_x,y as f64)));
                                arm_segments.entry(lane.clone()).or_default().push(PendingArmSeg {
                                    seg: layout::BranchSeg {
                                        paint_only:true, p1:(parent_x,y2 as f64), p2:(parent_x,y as f64),
                                        state:state_of(rap,&state), title:String::new(), inactive_arm:None, own_row:true,
                                        rows:(r2,row), provenance:format!(" data-rv-leg=\"{lane}\""),
                                    },is_jump:false,sites:(None,None),
                                });
                            }
                        }
                    }
                    // (An inactive stretch renders the branch's control edges:
                    // from its fork, into its join, where it reaches them.)
                    let route = crate::facts::draw_model::sites::Route { raw: Vec::new(), drawn: Leg::default() };
                    let control = |role| body.model.sites.find(place.place_ix, SiteOrigin::Control { branch: Some((*key).clone()), role, point: None }, &route);
                    let from_site = (p == fork).then(|| control("fork")).flatten();
                    let to_site = destination.or_else(|| to_join.and_then(|_| control("join")));
                    // A port created solely by moving the binding dot can
                    // connect a previously undrawn stretch. It needs paint
                    // only. Existing guides keep their captions and targets.
                    let target = at.get(&(lane.clone(), q)).filter(|d| {
                        (d.events.contains(&"move") || d.events.contains(&"duplicate"))
                            && d.at.iter().any(|loc| {
                                body.model.committed_arms.get(loc) == Some(&(**key, arm.index))
                            })
                    });
                    let extension = crate::text_oracle::v2::enabled()
                        && q == q0 && q != join && target.is_some()
                        && !drawn.iter().any(|&(start, _)| start == q)
                        && !kept.iter().any(|&(start, _, _)| start == q);
                    // A failed guard can release a shared view on this very
                    // arm. Its path to the fallback move is active.
                    let release = at.get(&(lane.clone(), p)).filter(|d| {
                        extension && p == fork && entry_slants.contains(&lane)
                            && (d.events.contains(&"static_reacquire") || d.events.contains(&"conditional_release"))
                    });
                    let (from_site, to_site, rule, paint) = if let Some((_, a, b)) = resumed {
                        (Some(a), Some(b), "observed", shown)
                    } else if let Some(d) = release {
                        (d.identity.sites.first().copied(),
                         target.and_then(|e| e.identity.sites.first().copied()),
                         "entry", state_of(rap, &state))
                    } else {
                        (from_site, to_site, if entering { "entry" } else { "inactive_arm" }, shown)
                    };
                    // A committed pattern leading to a break runs on
                    // the last part of the approach. Only rows belonging
                    // to earlier siblings are a bypass.
                    let terminal = extension && arm.breaks_to.is_some()
                        && target.is_some_and(|d| d.events.contains(&"move"))
                        && own.is_some_and(|(first, _)| first == q)
                        && matches!(arm.exits.as_slice(), [exit] if *exit >= q);
                    let prior = terminal.then(|| branch.arms.iter().filter_map(|a| a.rows.map(|(_, end)| end))
                        .filter(|&end| p < end && end < q).max().and_then(y_of)).flatten();
                    let (rule, paint) = if terminal && prior.is_none() {
                        ("entry", state_of(rap, &state))
                    } else { (rule, paint) };
                    let site = target.and_then(|d| d.identity.sites.first().copied());
                    let mut carry = |sy: i64, ex: f64, ey: i64, rows, state, is_jump: bool, sites| {
                        strokes.push(((x, sy as f64), (ex, ey as f64)));
                        arm_segments.entry(lane.clone()).or_default().push(PendingArmSeg {
                            seg: layout::BranchSeg {
                                paint_only: true, p1: (x, sy as f64), p2: (ex, ey as f64),
                                state, title: String::new(), inactive_arm: None, own_row: !is_jump,
                                rows, provenance: format!(" data-rv-leg=\"{lane}\""),
                            },
                            is_jump, sites,
                        });
                    };
                    if let Some((before, start)) = prior.filter(|&(_, y)| terminal && y > top && y < low) {
                        if let Some(last) = segments.last_mut() { last.3 = start; }
                        carry(start, x, low, (before, r2), state_of(rap, &state), false, (None, site));
                    }
                    // Only the terminal move reaches the post-loop
                    // part of a split latch. Run past the repeating
                    // join on the arm. Use the exit's actual paint,
                    // which knows if any variant payload is left.
                    let landing = (|| {
                        if !terminal || x == parent_x { return None; }
                        let latch = arm.breaks_to?;
                        let after = place.plan.lanes.get(&parent)?.spans.iter().find(|s| {
                            s.from == join && s.before_latch.as_ref().is_some_and(|pass| pass.0 == latch)
                        })?;
                        if after.state.init != crate::facts::table::Init::Partly
                            || branch.arms.iter().any(|a| a.index != arm.index && a.latch_row != Some(latch))
                            || at.keys().any(|(l, r)| l == &lane && q < *r && *r <= latch)
                        {
                            return None;
                        }
                        let (end, base) = y_of(latch)?;
                        let (moved, ..) = cs.trunk_lines.iter().find(|(_, line, (from, _), _, _, sites)| {
                            *from == latch && line.x1 == parent_x && line.y1 == base
                                && *sites == (after.sites.from, after.sites.to)
                        })?;
                        (low + SLANT < base).then_some((end, base, after.sites.to, moved.clone()))
                    })();
                    if let Some((end, base, dest, moved)) = landing {
                        let corner = base - SLANT;
                        carry(low, x, corner, (r2, end), moved.clone(), true, (site, dest));
                        carry(corner, parent_x, base, (r2, end), moved, true, (site, dest));
                    }
                    let ident = span_identity(body_ix, &crate::facts::draw_model::SpanSites {
                        from: from_site, to: to_site, through: Vec::new(), rules: vec![rule] });
                    for (sx, sy, ex, ey) in segments {
                        strokes.push(((sx, sy as f64), (ex, ey as f64)));
                        arm_segments.entry(lane.clone()).or_default().push(PendingArmSeg {
                            seg: layout::BranchSeg {
                                paint_only: extension || pass_exit.is_some() && own.is_some_and(|(_, hi)| p >= hi),
                                p1: (sx, sy as f64), p2: (ex, ey as f64), state: paint.clone(), title: title.clone(),
                                inactive_arm: None, own_row: false, rows: (r1, r2), provenance: format!(" data-rv-leg=\"{lane}\"{ident}{mark}"),
                            },
                            is_jump: false,
                            sites: (from_site, to_site),
                        });
                    }
                    bottom = bottom.max(y2);
                }
            }
        }
    }
    if crate::text_oracle::v2::enabled() {
        continuations::connect(cc, cs, anchors, strokes, &y_of);
    }
    rs.bottom = bottom;
}

/// Stage 2k: attaches dead-region notes to column strokes, paints trunk lines,
/// preparation strokes, arm segments, and merges contiguous reference trunk runs.
fn flush_column_lines_and_runs(
    cc: &ColCtx<'_>,
    rs: &mut RenderState<'_>,
    cs: &mut ColState<'_>,
    anchors: &SiteLayout,
) {
    let hash = cc.hash;
    let data = cc.data;
    let body = cc.body;
    let place = cc.place;
    let rap = cc.rap;
    let plan = cc.plan;
    let recording = cc.recording;
    let body_ix = cc.body_ix;
    let y_of = |line: usize| rs.display.get(&ModelRow(line)).map(|&SvgRow(row)| (row, get_y_axis_pos(row)));
    let source_line = |row: usize| rs.svg_rows.model_row(SvgRow(row)).0;
    let bodies = rs.bodies;
    let vd = rs.vd;
    let body_cols = &rs.body_cols;
    let source_to_panel = &rs.source_to_panel;
    let output = &mut *rs.output;
    let registry = rs.registry;
    let plan_only = rs.plan_only;
    let rctx = &mut *rs.rctx;
    let mut bottom = rs.bottom;
    let painted = &mut rs.painted;
    let strokes = &mut rs.strokes;
    let pending_strokes = &mut rs.pending_strokes;
    let noted_regions = &mut rs.noted_regions;
    let at = &cs.at;
    let exits_at = &cs.exits_at;
    let mut trunk_lines = std::mem::take(&mut cs.trunk_lines);
    let prep_strokes = std::mem::take(&mut cs.prep_strokes);
    let mut arm_segments = std::mem::take(&mut cs.arm_segments);
    split_joins::separate(&mut arm_segments, strokes);
    let mut trunk_runs = std::mem::take(&mut cs.trunk_runs);
    // N2 (answer 4): each region of code that never runs gets one note
    // on this column, on the stroke beside it: one that runs past the
    // region's last row (overlapping it most), else one that ends on
    // the row above it. (A mark names no row past its own, G6: the
    // latter says "the code just below". A stroke already describing
    // the checked path says it never runs.)
    for region in &body.dead_regions {
        let (a, b) = region.rows;
        let overlap = |(p, q): (usize, usize)| q.min(b) as i64 - p.max(a) as i64;
        // (trunk stroke index, or arm lane and display rows)
        let mut best: Option<((bool, i64, usize), Result<usize, (Leg, (usize, usize))>)> = None;
        let mut consider = |rows: (usize, usize), target: Result<usize, (Leg, (usize, usize))>| {
            let (p, q) = rows;
            let past = p <= b + 1 && q >= b;
            if !past && q + 1 != a { return; }
            let key = (!past, -overlap(rows), p);
            if best.as_ref().is_none_or(|(k, _)| key < *k) { best = Some((key, target)); }
        };
        for (i, (_, _, rows, ..)) in trunk_lines.iter().enumerate() { consider(*rows, Ok(i)); }
        for (lane, segs) in arm_segments.iter().filter(|(lane, _)| !cc.exit_stub(lane)) {
            for ps in segs { consider((source_line(ps.seg.rows.0), source_line(ps.seg.rows.1)), Err((lane.clone(), ps.seg.rows))); }
        }
        let Some(((below, ..), target)) = best else { continue };
        let Some((note, note_clauses)) = dead_region_note_clauses(region, &source_to_panel, !below, region_owner(bodies, body, region)) else { continue };
        noted_regions.insert((body.function.body.index, region.rows));
        let add = |title: &mut String| {
            if title.starts_with(titles::CHECKED_PATH_TOOLTIP) || title.contains(&note) { return; }
            let text = if note_clauses.len() == 2 && title.contains(note_clauses[1].text.trim_end_matches('.')) {
                note_clauses[0].text.clone()
            } else {
                note.clone()
            };
            title.push_str(&format!("&lt;br&gt;{text}"));
        };
        match target {
            Ok(i) => add(&mut trunk_lines[i].1.title),
            Err((lane, rows)) => for ps in arm_segments.get_mut(&lane).into_iter().flatten().filter(|s| s.seg.rows == rows) { add(&mut ps.seg.title); },
        }
    }
    for (shown, line, _, display_rows, kind, sites) in trunk_lines {
        let painted = bindings::stroke(cc, sites);
        let (owner_key, is_member) = line_panel_key(rap, data);
        pending_strokes.push(PendingStroke::Line(PendingLine {
            owner_key, is_member, hash, rap: painted, data: data.clone(), state: shown,
            line, display_rows, is_jump: false, kind, sites,
        }));
    }
    let prep_ends: Vec<(Leg, usize, usize)> = prep_strokes.iter().map(|(l, p, q, _)| (l.clone(), *p, *q)).collect();
    for (lane, from, to, title) in prep_strokes {
        // Mutually exclusive preparations can wait for the same store on
        // this lane. End each earlier run at the next preparation. Painting
        // both runs through to the store can fill the gaps in the dashes.
        let to = if crate::text_oracle::v2::enabled() {
            prep_ends.iter()
                .filter(|(other, start, store)| *other == lane && from < *start && *start < to && *store == to)
                .map(|(_, start, _)| *start)
                .min()
                .unwrap_or(to)
        } else { to };
        let (Some((r1, row_y1)), Some((r2, row_y2))) = (y_of(from), y_of(to)) else { continue };
        let (y1, y2) = (cc.stroke_end_y(anchors, &lane, from, row_y1, true, None), cc.stroke_end_y(anchors, &lane, to, row_y2, false, None));
        if y2 <= y1 { continue; }
        let x = anchors.x_of(&lane);
        let shown = State::FullPrivilege { s: LineState::Uninit };
        strokes.push(((x, y1 as f64), (x, y2 as f64)));
        let rv = Rv::new(rv_attrs::LINE).state(&shown).var_for(*rap.hash(), rap.name(), &rctx.column_ids).rows(r1, r2).attrs();
        let line = VerticalLineData { line_class: String::new(), hash, x1: x, x2: x, y1, y2, title,
            opacity: 1.0, dasharray: "none".to_owned(), rv: format!(" data-rv-leg=\"{lane}\" data-rv-prep=\"true\"{rv}") };
        let (owner_key, is_member) = line_panel_key(rap, data);
        pending_strokes.push(PendingStroke::Line(PendingLine {
            owner_key, is_member, hash, rap: rap.clone(), data: data.clone(), state: shown,
            line, display_rows: (r1, r2), is_jump: false, kind: rv_attrs::LINE, sites: (None, None),
        }));
        bottom = bottom.max(y2);
    }
    // Paint complete arm runs with the shared geometry primitive. All
    // pieces keep their model cell and title; contiguous hollow pieces
    // receive bevels at their corners and share a hover region.
    for (lane, mut segments) in arm_segments {
        painted.branch_cols.extend(segments.iter().filter(|s| (s.seg.p1.0 - s.seg.p2.0).abs() <= 0.5).map(|s| (s.seg.p1, s.seg.p2)));
        let arm = place.plan.lanes[&lane].arm.as_ref().expect("an arm lane");
        let branch = &plan[&arm.branch];
        let Some(own) = branch.arms.iter().find(|a| a.index == arm.index) else { continue };
        let branch_id = arm.branch.0;
        segments.sort_by(|a, b| a.seg.p1.1.total_cmp(&b.seg.p1.1).then(a.seg.p2.1.total_cmp(&b.seg.p2.1)));
        // A loan that rustc ends on the edge selecting this arm is
        // already over when the arm starts. Put an isolated release at
        // the end of the bypass, before the first stretch of full use.
        // A loan both made and returned by a guard stays at the call.
        if crate::text_oracle::v2::enabled() && body.match_branches.contains(&arm.branch) {
            if let Some((row, _)) = own.rows {
                let key = (lane.clone(), row);
                if let (Some(e), Some(&y)) = (at.get(&key), anchors.dots.get(&key)) {
                    let releases = || e.ends.iter().map(|&i| &body.model.ends[i]);
                    if e.events.as_slice() == ["mutable_reacquire"] && e.mark.is_none()
                        && releases().any(|end| end.kind == crate::facts::semantics::LoanKind::Mutable)
                        && releases().all(|end| end.conditional && end.leg == lane
                            && end.occurrence.successor.is_some()
                            && end.remaining.as_ref().is_some_and(Vec::is_empty))
                    {
                        if let Some(turn) = segments.windows(2).find_map(|pair| {
                            let (prior, active) = (&pair[0].seg, &pair[1].seg);
                            (prior.p2 == active.p1 && active.p2 == (anchors.x_of(&lane), y as f64)
                                && active.p1.0 == active.p2.0 && active.p1.1 < active.p2.1
                                && matches!(prior.state, State::FullPrivilege { s: LineState::Gray })
                                && matches!(active.state, State::FullPrivilege { s: LineState::Full }))
                                .then_some(active.p1.1 as i64)
                        }) {
                            cs.entry_releases.insert(key, turn);
                        }
                    }
                }
            }
        }
        let own_y = own.rows.and_then(|(lo, hi)| Some((y_of(lo)?.1 as f64, y_of(hi)?.1 as f64)));
        let stop_at = exits_at.get(&lane).filter(|&&row| !at.contains_key(&(lane.clone(), row)))
            .and_then(|&row| Some((anchors.x_of(&lane), anchors.on_lane(&lane, y_of(row)?.1) as f64)));
        let (owner_key, is_member) = arm_panel_key(data);
        pending_strokes.push(PendingStroke::Arm(PendingArm {
            owner_key, is_member, hash, rap: rap.clone(), branch: branch_id as usize, arm: arm.index,
            own_y, split_row: branch.fork.and_then(|row| y_of(row)).map_or(0.0, |(_, y)| y as f64),
            stop_at, group_attrs: format!(" data-rv-leg=\"{lane}\""), segments,
            decorative: crate::facts::draw_model::cells::stub_fork(branch.why),
        }));
    }
    // A reference's bracket spans each run of its live trunk strokes.
    type Run = (usize, i64, usize, i64, State, std::ops::Range<usize>, crate::facts::draw_model::SpanSites);
    let mut run: Option<Run> = None;
    let mut flush = |run: Option<Run>, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>| {
        let Some((r1, y1, r2, y2, state, rows, sites)) = run else { return };
        if y2 - y1 < LINE_SPACE as i64 { return; }
        // A bracket describes its entire run, including repoints: what
        // the reference can refer to on any of its strokes' rows
        // (unknown on any row: unknown for the span).
        let lenders = reference_lenders_over(body, &vd.state_table, place, rap, &Leg::default(), rows, &body_cols);
        let mark = stroke_mark(recording, body_ix, hash, &Leg::default(), source_line(r1), source_line(r2), None, None);
        if !plan_only {
            let token = body.claims.as_ref().and_then(|_| {
                use crate::facts::claims::{lanes, LaneId, MarkRef};
                let [p] = body.model.sites.places[place.place_ix.0 as usize].typed.as_slice() else { return None };
                if !p.projection.is_empty() { return None; }
                let trunk = place.plan.lanes.get(&Leg::default())?;
                let i = lanes(&body.model).position(|l| std::ptr::eq(l, trunk))?;
                let span = MarkRef::Stroke { lane: LaneId(i as u32), from: sites.from?, to: sites.to? };
                Some(text_claims::Binding::Bracket(span).token(body, p.local, rap.name()))
            });
            append_reference_bracket(output, registry, &mut painted.brackets, vd, rap, data, (r1, r2), (y1, y2), &state, token,
                lenders.as_ref().map(|ls| if body.model.sites.places[place.place_ix.0 as usize].typed.iter()
                    .any(|p| exposed_span(body, p.local, &sites)) { uncertain_lender(rap, ls) } else { titles::reference_lender_title(rap, ls) }).as_deref(), &format!("{}{mark}", span_identity(body_ix, &sites)), &rctx.column_ids);
        }
    };
    for (r1, y1, r2, y2, state, rows, sites) in std::mem::take(&mut trunk_runs) {
        match &mut run {
            Some((_, _, end_r, end_y, st, sources, all_sites)) if *end_y == y1 && std::mem::discriminant(st) == std::mem::discriminant(&state) => {
                *end_r = r2; *end_y = y2;
                // (A bracket runs from its first stroke's site to its last's.)
                for s in all_sites.to.into_iter().chain(sites.from).chain(sites.through.iter().copied()) {
                    if Some(s) != all_sites.from && !all_sites.through.contains(&s) { all_sites.through.push(s); }
                }
                all_sites.to = sites.to;
                all_sites.through.retain(|s| Some(*s) != all_sites.to);
                for r in &sites.rules { if !all_sites.rules.contains(r) { all_sites.rules.push(r); } }
                sources.end = rows.end;
            }
            _ => { flush(run.take(), output); run = Some((r1, y1, r2, y2, state, rows, sites)); }
        }
    }
    flush(run.take(), output);
    // lfF: a scope end on a path that leaves early (a `return`, a `?`),
    // with nothing dropped, that no stroke of its lane reaches and that
    // isn't its lane's last mark (the lane goes on below it, on the
    // path that didn't leave): a dot there would float in the column
    // between its line's end and its last mark. It isn't drawn; what it
    // says goes on the lane's mark above it, the line's end, "At L<n>:
    // …" (D46.1). (A column's own last mark, its scope end after its
    // line ended at a last use, stays a lone dot, as rv3 draws it.)
    cs.prep_ends = prep_ends;
    rs.bottom = bottom;
}

/// Stage 2l: folds floating scope-only dots onto their enclosing marks, merges
/// slot stores, and pushes each rendered `SingleDot` onto `rs.pending_dots` and `rs.col_dots`.
fn fold_floating_dots_and_emit_pending_dots(
    cc: &ColCtx<'_>,
    rs: &mut RenderState<'_>,
    cs: ColState<'_>,
    anchors: &SiteLayout,
    ctx_exit_conditions: &BTreeMap<Location, String>,
    parts: &[(ModelBoundary, (String, PlacePhrase))],
) {
    let hash = cc.hash;
    let data = cc.data;
    let body = cc.body;
    let place = cc.place;
    let rap = cc.rap;
    let plan = cc.plan;
    let recording = cc.recording;
    let body_ix = cc.body_ix;
    let census = cc.census;
    let y_of = |line: usize| rs.display.get(&ModelRow(line)).map(|&SvgRow(row)| (row, get_y_axis_pos(row)));
    let vd = rs.vd;
    let body_cols = &rs.body_cols;
    let layout_cols = &rs.layout_cols;
    let mut bottom = rs.bottom;
    let col_dots = &mut rs.col_dots;
    let pending_dots = &mut rs.pending_dots;
    let floating_ends = &mut rs.floating_ends;
    let strokes = &rs.strokes;
    let ColState { mut at, mut slot_stores, mut slot_hold_ids, slot_conditions, mut slot_stored_refs, exit_drops, members, drawn_spans, prep_ends, .. } = cs;
    let scope_only = |e: &DotEntry| !e.drop && e.mark.is_none() && !e.events.is_empty()
        && e.events.iter().all(|ev| matches!(*ev, "ref_go_out_of_scope" | "owner_go_out_of_scope" | "exit_path_scope_end"));
    let reached = |lane: &Leg, row: usize| drawn_spans.get(lane).is_some_and(|spans| spans.iter().any(|&(p, q)| p <= row && row <= q))
        || prep_ends.iter().any(|(l, p, q)| l == lane && (*p == row || *q == row));
    // (The scope end is on a written exit's route, a `return`, `?`,
    // `break` or `continue` leaving on that row; and the lane's later
    // mark is on a row that runs: where code after the exit never runs,
    // the exit's dot is the column's last mark at runtime.)
    let exit_route = |lane: &Leg, row: usize| place.boundaries.iter().any(|o| o.row == row && o.structure == "fn_exit"
        && o.route.as_ref().is_some_and(|r| r.kind.is_some()) && mark_lane(plan, o) == *lane);
    let dead = |row: usize| body.dead_regions.iter().any(|region| (region.rows.0..=region.rows.1).contains(&row));
    // (And the row has another home for what it says, D46: a mark of
    // another drawn column that acts there, or that column's line across
    // the row; never a new function-header label.)
    let other_home = |row: usize| body.model.places.values().any(|p| p.place_ix != place.place_ix
        && body.model.sites.places[p.place_ix.0 as usize].typed.iter().any(|id|
            layout_cols.column_for_place(body.function.body, id).is_some()
                || layout_cols.column_for_synthetic(body.function.body, id).is_some())
        && (p.boundaries.iter().any(|o| o.row == row && o.selection.is_dot()
                && o.effects.iter().any(|e| !matches!(e, Fx::ScopeEnd | Fx::StorageDead | Fx::Drop)))
            // (a drop where its line arrives, or its line drawn on through
            // the row: a stroke runs between two marks of its own)
            || p.plan.lanes.values().any(|l| l.spans.iter().any(|sp| has_value(&sp.state) && sp.from < row && row <= sp.to
                && p.boundaries.iter().any(|o| o.row == sp.from && o.selection.is_dot())
                && p.boundaries.iter().any(|o| o.row == sp.to && o.selection.is_dot()
                    && (row < sp.to || !o.drops.is_empty() || o.effects.contains(&Fx::Drop)))))));
    // lfN (R9, D29/D9): likewise a join mark, and nothing else, on the
    // trunk where no stroke of the column reaches it: every lane ended
    // above it (its last use, a move in each arm), so the paths meet
    // nowhere on the column and the dot would float. What it says goes
    // on the column's own next mark below, "At L<n>: …" (D46.1); never
    // on another column's mark, whose join it would seem to describe.
    let join_only = |e: &DotEntry| !e.drop && !e.events.is_empty()
        && e.events.iter().all(|ev| *ev == "branch_join");
    // (A join's legs arrive on its arms' lanes: it floats only where no
    // stroke of the column reaches it. Only the trunk's join, whose dot
    // is on the trunk's x: an arm's inner join sits on its parent's port.)
    // (By the strokes drawn, an arm's inactive stretch too: one that
    // ends at the dot, or runs down through it.)
    let reached_any = |lane: &Leg, row: usize| y_of(row).is_none_or(|(_, ry)| {
        let (dx, dy) = (anchors.x_of(lane), ry as f64);
        strokes.iter().any(|&((x1, y1), (x2, y2))| {
            let (x1, x2) = (x1 as f64, x2 as f64);
            let end = |x: f64, y: f64| (x - dx).abs() <= 6.0 && (y - dy).abs() <= 6.0;
            end(x1, y1) || end(x2, y2) || (x1 - x2).abs() < 0.01 && (x1 - dx).abs() <= 3.0 && y1.min(y2) - 1.0 <= dy && dy <= y1.max(y2) + 1.0
        })
    }) || prep_ends.iter().any(|(_, p, q)| *p == row || *q == row);
    let below = |lane: &Leg, row: usize| at.keys().filter(|(l, r)| l == lane && *r > row).map(|(_, r)| *r).min();
    let floating: Vec<((Leg, usize), Result<Option<(Leg, usize)>, (Leg, usize)>)> = at.iter()
        .filter(|((lane, row), e)| !reached(lane, *row) && (scope_only(e) && exit_route(lane, *row) && other_home(*row)
                && at.keys().any(|(l, r)| l == lane && r > row && !(*row + 1..=*r).any(&dead))
            || join_only(e) && lane.is_empty() && !reached_any(lane, *row) && below(lane, *row).is_some()))
        .filter_map(|((lane, row), e)| {
            let above = at.keys().filter(|(l, r)| l == lane && r < row).map(|(_, r)| *r).max();
            if scope_only(e) { above?; }
            if !scope_only(e) { return Some(((lane.clone(), *row), Err((lane.clone(), below(lane, *row)?)))); }
            Some(((lane.clone(), *row), Ok(above.map(|above| (lane.clone(), above)))))
        }).collect();
    // (A join that floats moves to the column's next mark that stays:
    // past any join below it that floats too.)
    let gone: BTreeSet<(Leg, usize)> = floating.iter().map(|(from, _)| from.clone()).collect();
    let floating: Vec<_> = floating.into_iter().filter_map(|(from, to)| match to {
        Err((lane, _)) => {
            let next = at.keys().filter(|(l, r)| *l == lane && *r > from.1 && !gone.contains(&(l.clone(), *r))).map(|(_, r)| *r).min()?;
            Some((from, Err((lane, next))))
        }
        ok => Some((from, ok)),
    }).collect();
    for (from, to) in floating {
        let Some(moved) = at.remove(&from) else { continue };
        let to = match to {
            Ok(Some(to)) => to,
            Ok(None) => {
                let mut metas = moved.metas;
        metas.resize(moved.lines.len(), LineMeta::default());
        let paired: Vec<(String, LineMeta)> = moved.lines.into_iter().zip(metas).collect();
        floating_ends.push((body.function.body.index, from.1, rap.name().clone(), paired, moved.identity));
                continue;
            }
            Err(next) => {
                let Some(target) = at.get_mut(&next) else { continue };
                // (The same statement from two joins above is stated
                // once, at the first: the paths already meet there.)
                let mut ix = target.lines.iter().take_while(|l| l.starts_with("At L")).count();
                for line in moved.lines {
                    let said = format!(": {}", lower_first(&line));
                    if target.lines.iter().any(|l| l.starts_with("At L") && l.ends_with(&said)) { continue; }
                    target.lines.insert(ix, format!("At L{}{said}", crate::row_space::shown_line(from.1)));
                    target.keys.insert(ix, None);
                    target.metas.insert(ix, LineMeta::default());
                    ix += 1;
                }
                target.identity.extend(&moved.identity);
                continue;
            }
        };
        if census {
            for t in moved.identity.effect_tokens() { eprintln!("RV3_ORIGIN\t{}\t{}\t{}\t{}\t{t}\tmoved:floating_exit_scope_end\t{}", body.model.function, rap.name(), from.1, from.0, sites_token(body_ix, &moved.identity.sites)); }
        }
        // (Its clauses are statements about its own row, G6: they take
        // D44/D46's homes there, `floating_ends`, as a temporary's drop
        // does. The column's mark above keeps the exit ends they state,
        // so they aren't stated twice.)
        let mut metas = moved.metas;
        metas.resize(moved.lines.len(), LineMeta::default());
        let paired: Vec<(String, LineMeta)> = moved.lines.into_iter().zip(metas).collect();
        floating_ends.push((body.function.body.index, from.1, rap.name().clone(), paired, moved.identity));
        let Some(target) = at.get_mut(&to) else { continue };
        for end in moved.stated_ends { if !target.stated_ends.contains(&end) { target.stated_ends.push(end); } }
    }
    let (owner_key, is_member) = if data.is_struct_group { (data.owner as i64, data.is_member) } else { (-1, false) };
    let qualify_store = |key: &(Leg, usize), mut meta: LineMeta| {
        if let Some(Some(words)) = slot_conditions.get(key) { meta.qualifiers.push(cond_part_qual(words)); }
        meta
    };
    for (key, store) in std::mem::take(&mut slot_stores) {
        if let Some(entry) = at.get_mut(&key) {
            // An existing init/reassignment sentence already states
            // the store; it does not state the new reference's lender.
            for (line, meta) in store {
                // When a release already names these exact candidates for
                // the current reference, don't repeat them as a runtime choice.
                let name = styled_name_html(rap.name());
                if let Some(pair) = line.strip_prefix(&format!("{name} can refer to ")) {
                    let checker = format!("The borrow checker considers {} possible sources for {name};", pair.replace(" or ", " and "));
                    if entry.lines.iter().any(|l| l.starts_with(&checker)) { continue; }
                }
                entry.add_line_meta(line, None, qualify_store(&key, meta));
            }
        }
    }
    for (key, ids) in std::mem::take(&mut slot_hold_ids) {
        if let Some(entry) = at.get_mut(&key) {
            let redundant_reborrow = |id: usize| -> bool {
                let Some(loan) = vd.state_table.loan(body.function, id) else { return false };
                if loan.payload.is_some() { return false; }
                let Some(through) = loan.through.as_deref() else { return false };
                loan.lender == format!("*{through}")
                    && !loan.made_through.is_empty()
                    && loan.made_through.iter().all(|&p| {
                        vd.state_table.loan(body.function, p).is_some_and(|pi| {
                            pi.source == crate::facts::schema::LoanSource::Borrow
                                && !vd.state_table.static_data(body.function, p)
                                && (ids.contains(&p)
                                    || pi.lender_place.is_some()
                                        && ids.iter().any(|&other| {
                                            other != id
                                                && vd.state_table.loan(body.function, other).is_some_and(|oi| {
                                                    oi.source == crate::facts::schema::LoanSource::Borrow
                                                        && oi.lender_place == pi.lender_place
                                                })
                                        }))
                        })
                    })
            };
            let names: BTreeSet<String> = ids.iter().filter(|&&id| !redundant_reborrow(id)).filter_map(|&id| {
                // (No loan keeps a constant borrowed: `display_loan_sources`.)
                // (hfix1 C5: nor one through a raw pointer, `&mut *h.raw`:
                // the borrow checker tracks no loan there, CR13.)
                let loan = vd.state_table.loan(body.function, id).filter(|_| !vd.state_table.static_data(body.function, id))
                    .filter(|i| !i.through_raw)?;
                loan.payload.as_ref().map(crate::svg_generator::hover_messages::projected_place_html)
                    .or_else(|| titles::display_loan_sources(&vd.state_table, body.function,
                        rap.name(), &BTreeSet::from([id]), body_cols).into_iter().flatten().next())
            }).collect();
            if !names.is_empty() {
                let mut meta = qualify_store(&key, LineMeta::default());
                if names.len() == 1 && ids.len() == 1 && place.locals.len() == 1 {
                    let k = *ids.first().unwrap();
                    if let Some(at) = vd.state_table.loan(body.function, k).and_then(|i| i.issue) {
                        let local = *place.locals.iter().next().unwrap();
                        meta.tokens.push(text_claims::Point::Issue(k).token(
                            body,
                            local,
                            rap.name(),
                            at,
                        ));
                    }
                }
                entry.add_line_meta(
                    format!("The borrow checker keeps {} borrowed while {} is in use",
                        and_list(&names.into_iter().collect::<Vec<_>>()), styled_name_html(rap.name())),
                    None,
                    meta,
                );
            }
        }
    }
    for (key, stored) in std::mem::take(&mut slot_stored_refs) {
        if let Some(entry) = at.get_mut(&key) {
            let clauses: Vec<String> = stored.iter().map(|component| {
                let targets = titles::reference_target_labels(&component.targets);
                format!("{}reference stored in {} {} {}",
                    if component.optional { "When present, the " } else { "The " },
                    component.component.to_html(),
                    if targets.len() == 1 { "refers to" } else { "can refer to" },
                    targets.into_iter().collect::<Vec<_>>().join(" or "))
            }).collect();
            if !clauses.is_empty() {
                for line in &mut entry.lines { *line = line.replace(titles::REFERENCES_UNKNOWN, ""); }
                entry.add_line_meta(clauses.join(". "), None, qualify_store(&key, LineMeta::default()));
            }
        }
    }
    for ((leg, row), DotEntry { mut events, mut lines, mut keys, mut metas, drop, mark, at: locations, projected_access, identity, marks, stated_ends, scope_legs, .. }) in at {
        let drop = drop || exit_drops.get(&(leg.clone(), row)).is_some_and(|ends| ends.iter().any(|e| stated_ends.contains(e)));
        // Task C: scope ends of two arms the dot's lane doesn't divide
        // (an `if let` chain's failed test and its body, both drawn on
        // the trunk) that say different things: each is stated on its
        // own path (G3), by its leg's arm.
        if scope_legs.iter().map(|(l, _, _)| l).collect::<BTreeSet<_>>().len() > 1 && scope_legs.iter().all(|(l, _, _)| !l.is_empty()) {
            metas.resize(lines.len(), LineMeta::default());
            for (leg, own, own_locals) in &scope_legs {
                let place_typed = boundary_typed(&body.model.sites.places[place.place_ix.0 as usize].typed, own_locals);
                let bound = place_typed.is_empty() || place_typed.iter().any(|p| bound_place_on_path(body, p, leg));
                let label = leg_arms(leg).into_iter().rev().find_map(|(branch, arm)| body.arm_labels.get(&branch)?.get(arm).cloned());
                if bound && label.is_none() { continue; }
                for text in own {
                    let shared = scope_legs.iter().any(|(other, theirs, _)| other != leg && theirs.contains(text));
                    let led = lines.iter().position(|l| l == text).and_then(|i| metas[i].path_led.clone());
                    let said = led.as_deref().map_or(text.as_str(), |b| b.trim_end_matches('.'));
                    if shared || said.starts_with("If ") || said.starts_with("On ") { continue; }
                    if let Some(i) = lines.iter().position(|l| l == text) {
                        if !metas[i].qualifiers.is_empty() && !metas[i].leg_qualifier { continue; }
                        // (The prefix names the path: a shared dot's suffix
                        // qualifier would say it twice.)
                        metas[i].qualifiers.clear();
                        metas[i].leg_qualifier = false;
                        if !bound {
                            let q = if let Some((words, is_guard)) = place_typed.iter().find_map(|p| body.binding_chain_condition.get(&p.local)) {
                                if *is_guard { PathQualifier::guard_false(with_code_spans(words)) } else { cond_part_qual(words) }
                            } else {
                                let plain = format!("If {} was bound and the condition is false", rap.name());
                                let styled = format!("If {} was bound and the condition is false", styled_name_html(rap.name()));
                                PathQualifier::chain_test(styled, plain)
                            };
                            metas[i].qualifiers.push(q);
                        } else if let Some(label) = &label {
                            let bare = said;
                            lines[i] = format!("{}, {}", crate::svg_generator::hover_messages::on_arm_path(label, crate::svg_generator::hover_messages::escape_tooltip_name), lower_first(bare));
                            if !metas[i].clauses.is_empty() {
                                metas[i].clauses[0].text = format!("{}, {}", crate::svg_generator::hover_messages::on_arm_path(label, crate::svg_generator::hover_messages::escape_tooltip_name), lower_first(&metas[i].clauses[0].text));
                            }
                        }
                    }
                }
            }
        }
        if census && y_of(row).is_none() {
            for t in identity.effect_tokens() { eprintln!("RV3_ORIGIN\t{}\t{}\t{row}\t{leg}\t{t}\tskipped:no_display_row\t{}", body.model.function, rap.name(), sites_token(body_ix, &identity.sites)); }
        }
        let x = cc.dot_x(anchors, &leg, &mark) as i64;
        // A change the facts don't explain is only stated on a dot
        // that has nothing else to say.
        if events.len() > 1 {
            if let Some(i) = events.iter().position(|e| *e == "unexplained") {
                events.remove(i);
                let unexplained = format!("{}'s access changes here", styled_name_html(rap.name()));
                if let Some(i) = lines.iter().position(|l| *l == unexplained) { lines.remove(i); keys.remove(i); metas.remove(i); }
                // (Said with its reason, the part's own clause stays.)
            }
        }
        // A clause another clause of the mark already states in full
        // (two boundaries' "s goes out of scope", one of which says
        // what is dropped) is a repeat (G4).
        // (Each kept clause keeps its `LineKey` and `LineMeta`.)
        metas.resize(lines.len(), LineMeta::default());
        if events.contains(&"exit_path_drop") && events.contains(&"owner_drop_at_reassign") {
            for (line, meta) in lines.iter_mut().zip(&metas) {
                if meta.acquire_kind.is_some() && meta.qualifiers.is_empty() {
                    *line = format!("If the assignment runs, {line}");
                }
            }
        }
        let full: Vec<String> = lines.iter().zip(&metas).map(|(l, m)| rendered_line(l, m)).collect();
        let repeat = |r: &str| full.iter().any(|m| m.len() > r.len() && m.starts_with(r)
            && matches!(m.as_bytes()[r.len()], b'.' | b';'));
        let kept: Vec<_> = lines.into_iter().zip(keys).zip(metas).zip(&full).filter(|(_, r)| !repeat(r)).map(|(x, _)| x).collect();
        let (lk, metas): (Vec<_>, Vec<_>) = kept.into_iter().unzip();
        let (lines, keys): (Vec<_>, Vec<_>) = lk.into_iter().unzip();
        let Some((r, row_y)) = y_of(row) else { continue };
        // (S5d: the dot's contract handle, `data-rv-mark`.)
        // A residual fork drawn on the attempted arm carries the leg of
        // that arm. The model member and all its sites stay the same.
        let drawn_leg = match (&mark, &cc.guard_exit) {
            (Some((false, key)), Some(exit)) if exit.fork_x(key).is_some() => &exit.guard,
            _ => &leg,
        };
        let contract_mark = (recording || crate::text_oracle::v2::enabled()).then(|| contract::MarkHandle::Dot { body: body_ix, hash, leg: drawn_leg.clone(), row,
            members: members.get(&(leg.clone(), row)).into_iter().flatten()
                .filter_map(|b| place.boundaries.iter().position(|o| std::ptr::eq(o, *b)).map(|i| (false, i))
                    .or_else(|| parts.iter().position(|(o, _)| std::ptr::eq(o, *b)).map(|j| (true, j)))).collect(),
            at: locations.iter().copied().collect() });
        // A fork or join dot at its branch's anchor; an arm's other dot
        // on its fork row at the top of the arm's column (the end of
        // the slant from the fork), on its join row at the bottom.
        let y = cs.entry_releases.get(&(leg.clone(), row)).or_else(|| anchors.dots.get(&(leg.clone(), row))).copied().unwrap_or_else(|| anchors.dot_port(&leg, row_y, &mark));
        bottom = bottom.max(y + 5);
        col_dots.entry((body.function.body.index, DotColumn(place.place_ix, hash), row_y)).or_default().push((x, y));
        let exit_conditions = ctx_exit_conditions.iter().filter(|(at, _)| locations.contains(*at)).map(|(at, c)| (*at, c.clone())).collect();
        // (Task A: the scope ends the dot's clauses state, by their
        // own MIR occurrences.)
        let mut identity = identity;
        let mut metas = metas;
        for end in &stated_ends {
            for &local in &place.locals {
                let ends = scope_end_identity(&body.model, local, end);
                // (S5d: the scope end's effects are stated by its own
                // clause, the one keyed to it as its scope note is
                // (`(x, y, 2)` at its first location), not by every
                // line of the dot.)
                if recording {
                    let key = end.effect_locations.iter().map(|&at| { let (x, y) = body.model.exec_key(at); (x, y, 2u8) }).min();
                    let tokens: Vec<String> = ends.effects.iter().map(crate::facts::draw_model::sites::effect_stmt).collect();
                    for i in (0..lines.len()).filter(|&i| key.is_some() && keys.get(i).copied().flatten() == key) {
                        if metas.len() <= i { metas.resize(i + 1, LineMeta::default()); }
                        absorb_tokens(&mut metas[i].tokens, &tokens);
                    }
                }
                identity.extend(&ends);
            }
        }
        if census {
            for t in identity.effect_tokens() { eprintln!("RV3_ORIGIN\t{}\t{}\t{row}\t{leg}\t{t}\tpainted\t{}", body.model.function, rap.name(), sites_token(body_ix, &identity.sites)); }
            eprintln!("RV3_MARK\tdot\t{}\t{}\t{row}\t{leg}\tsites={}\teffects={}\tloans={}\tmarks={}\torigins={}\tevents={}\ttokens={}\tlocals={}", body.model.function, rap.name(),
                identity.sites.len(), identity.effects.len(), identity.loans.len(), marks.len(), identity.origins.join(","),
                events.join(","), identity.effect_tokens().join(" "), place.locals.iter().map(|l| l.as_usize().to_string()).collect::<Vec<_>>().join(","));
        }
        pending_dots.push(SingleDot {
            staged_stem: None,
            exit_spur: false,
            exit_junction: None,
            projected_access,
            body: body.function.body.index,
            locals: place.locals.clone(),
            at: locations,
            hash,
            x,
            y,
            owner_key,
            is_member,
            var: rap.name().clone(),
            row: r,
            events,
            lines,
            keys,
            metas,
            drop,
            notes: Vec::new(),
            dead: body.dead_regions.iter().any(|region| (region.rows.0..=region.rows.1).contains(&row)),
            stated_ends,
            exit_conditions,
            identity,
            drops: members.get(&(leg.clone(), row)).into_iter().flatten().flat_map(|b| b.drops.iter().cloned()).collect(),
            contract_mark,
        });
    }
    rs.bottom = bottom;
}

/// Stage 3: collects scope notes, drop-record notes, dead/partly-dead/loop/checked
/// region notes, and unhomed transfer/arrow notes for one `SingleBody`, then homes
/// each margin entry onto a dot, stroke, call logo, or `unplaced`.
fn collect_body_margin_and_unhomed<'a>(
    rs: &mut RenderState<'a>,
    body: &'a SingleBody,
    arrows: &ModelArrows,
    logo_notes: &mut BTreeMap<usize, Vec<crate::svg_generator::svg_frontend::statement::LogoNote>>,
    unplaced: &mut Vec<Unplaced<'a>>,
) {
    let (mut scope_notes, scope_targets) = collect_body_scope_notes(rs, body);
    collect_body_drop_record_notes(rs, body, &scope_targets, &mut scope_notes);
    let margin = collect_body_region_and_margin_entries(rs, body, arrows, scope_notes);
    place_body_margin_entries(rs, body, arrows, logo_notes, unplaced, margin);
}

/// Type alias for per-body scope-note map `(row, name) -> (clauses, identity)`.
type ScopeNotesMap = BTreeMap<(usize, String), (Vec<MarginClause>, MarkIdentity)>;

/// Type alias for per-body scope targets passed from Stage 3a to Stage 3b.
type ScopeTargets = Vec<(rustc_middle::mir::Local, String, crate::facts::ScopeEnd, usize, Option<(usize, String, usize)>)>;

/// Type alias for per-body margin map `row -> Vec<(name, clauses, identity)>`.
type MarginMap = BTreeMap<usize, Vec<(String, Vec<MarginClause>, MarkIdentity)>>;

/// Stage 3a: collects scope-end notes and staged residual drop notes for bindings
/// without their own drawn column dot, returning `(scope_notes, scope_targets)`.
fn collect_body_scope_notes(
    rs: &mut RenderState<'_>,
    body: &SingleBody,
) -> (ScopeNotesMap, ScopeTargets) {
    let vd = rs.vd;
    let body_cols = &rs.body_cols;
    let source_to_panel = &rs.source_to_panel;
    let svg_rows = rs.svg_rows;
    let rctx = &*rs.rctx;
    let exit_folds = &rs.exit_folds;
    let mut pending_dots = &mut rs.pending_dots;
    let stated_staged = &rs.stated_staged;
    let y_of = |line: usize| rs.display.get(&ModelRow(line)).map(|&SvgRow(row)| (row, get_y_axis_pos(row)));
    let mut scope_notes: BTreeMap<(usize, String), (Vec<MarginClause>, MarkIdentity)> = BTreeMap::new();
    let push_scope_note = |notes: &mut BTreeMap<(usize, String), (Vec<MarginClause>, MarkIdentity)>,
        row: usize, name: String, clause: MarginClause, id: Option<&MarkIdentity>| -> usize {
        let (clauses, identity) = notes.entry((row, name)).or_default();
        if let Some(id) = id { identity.extend(id); }
        let want = rendered_line(&clause.text, &clause.meta);
        if let Some(i) = clauses.iter().position(|c| rendered_line(&c.text, &c.meta) == want) {
            clauses[i].merge_from(clause);
            i
        } else {
            clauses.push(clause);
            clauses.len() - 1
        }
    };
    let mut scope_targets: Vec<(rustc_middle::mir::Local, String, crate::facts::ScopeEnd, usize, Option<(usize, String, usize)>)> = Vec::new();
    for (local, name, place, end) in &body.drops.scope_notes {
        let Some((display_row, _)) = y_of(end.row) else { continue };
        // (R3: an end a left-out mark stated is its exit fold's.)
        if exit_folds.iter().any(|f| f.body == body.function.body.index && f.name == *name && f.ends.contains(end)) { continue; }
        // (An exit taken before the binding's `let` finishes, `let n =
        // match … { Err(_) => continue }`: the binding never existed
        // on that path, so it has no scope to leave there.)
        if body.model.place_at(&PlaceId::local(*local)).is_some_and(|p| p.boundaries.iter()
            .any(|b| b.unbound && b.at.is_some_and(|at| end.effect_locations.contains(&at)))) { continue; }
        // The place's dot stating this end's MIR effect, else its dot
        // on the end's row.
        let column = |d: &&SingleDot| d.body == body.function.body.index && d.locals.contains(local) && d.var == *name;
        let dot = pending_dots.iter().position(|d| column(&d) && end.effect_locations.iter().any(|l| d.at.contains(l)))
            .or_else(|| pending_dots.iter().position(|d| column(&d) && d.row == display_row));
        // (rtfix1 F12: a Box's own mark on the end's row that already
        // says what its scope end does to it after a move out of it,
        // "… so no field is dropped. The Box's heap allocation is
        // freed.", states this normal scope end: not again as "the
        // initialized parts remaining in b are dropped here".)
        let box_stated = end.site.is_none() && end.box_contents_need_drop.is_some()
            && pending_dots.iter().filter(column).any(|d| d.row == display_row && d.lines.iter()
                .any(|l| l.contains("The Box's heap allocation") || l.contains("only its heap allocation")));
        if box_stated {
            if let Some(d) = pending_dots.iter().filter(column).find(|d| d.row == display_row) {
                scope_targets.push((*local, name.clone(), end.clone(), svg_rows.panel_line(SvgRow(d.row)).0, None));
            }
            continue;
        }
        // The existing triangle already states a whole-value drop, and
        // an exit dot states its own scope end, also when a shared
        // cleanup anchors it on another row.
        if let Some(d) = pending_dots.iter().filter(column).find(|d| d.stated_ends.contains(end)
            || (d.row == display_row || end.effect_locations.iter().any(|l| d.at.contains(l))) && d.drop
                && end.effect == crate::facts::schema::ScopeDrop::Whole) {
            scope_targets.push((*local, name.clone(), end.clone(), svg_rows.panel_line(SvgRow(d.row)).0, None));
            continue;
        }
        // (vfix6: every end of the place at this exit, also one that
        // drops nothing and so has no note of its own, `exit_group`:
        // told apart by their tests where those tell them apart, else
        // stated as one, `exit_merged`. `return c || consume(t);`
        // drops t only when c is true.)
        let original = end;
        let group = body.exit_group(std::iter::once(local), name, end);
        let exit = end.site.and_then(|_| body.exits.get(&end.row)).map(Vec::as_slice);
        let split = matches!(exit, Some([_])) && body.tests_split(group.iter().copied());
        let merged = body.exit_merged(&group, split);
        let end = merged.as_ref().unwrap_or(end);
        // Exit dots and notes state the same ScopeEnd through one
        // builder, including partial moves and the concrete type's drop note.
        let temp_creator = body.temp_sources.get(local).map(String::as_str);
        let is_temp = crate::svg_generator::hover_messages::is_temporary_name(name);
        let exit_text = |end: &crate::facts::ScopeEnd| {
            // (The column by its compiler place: a whole binding's note
            // is its local's; a field column's, its column's.)
            let ty = vd.state_table.column_value_type(body.function, place);
            let whole = place.local == *local && place.projection.is_empty();
            let note = if whole { body.model.drop_notes.get(local).cloned().unwrap_or_default() }
                else { body_cols.column_for_place(body.function.body, place).map(|r| r.drop_note()).unwrap_or_default() };
            let moved = end.moved.then(|| body.drops.moved_site(Some(*local), name,
                end.effect_locations.iter().next().copied(), &source_to_panel)).flatten();
            scope::exit_text(name, if ty.is_some_and(|t| t.resource) { "resource" } else { "value" },
                &note, end, ty.is_some_and(|t| t.needs_drop && t.reference.is_none()),
                body.drops.generic(Some(*local)), moved, temp_creator)
        };
        let (text, scope_here, scope_detail, states_drop, definite_drop_here, has_drop_flag, exit_clauses) = if end.site.is_some() {
            let et = exit_text(end);
            (et.text, et.scope_here, et.scope_detail, et.drops, et.definite_drop_here && !et.has_drop_flag, et.has_drop_flag, et.clauses)
        } else {
            (scope::scope_text(name, end, body.drops.generic(Some(*local))), false, scope::ScopeDetail::None, true, true, false, Vec::new())
        };
        let exit_words = |exit: Exit, end: &crate::facts::ScopeEnd| -> ExitCond {
            let ec = body.exit_condition(exit, end.row, end.site.and_then(|s| body.exit_positions.get(&s).copied()),
                end.row, &BTreeSet::from([*local]));
            ExitCond { text: body.with_exit_test(ec.text, end, split), loop_exit: ec.loop_exit }
        };
        // (lv2 item 3: whether an end's words name the test that reaches it,
        // `split`: those keep their condition.)
        let tested = |end: &crate::facts::ScopeEnd| split && body.exit_test(end).is_some();
        let apply_exit = |exit: Exit, ew: ExitCond, tested: bool, text: String, mut clauses: Vec<Clause>, scope_here: bool, scope_detail: scope::ScopeDetail, states_drop: bool, definite_drop_here: bool| {
            let (body_text, qualifiers) = if matches!(exit, Exit::Return) {
                // (lv2 item 3: none on a sole `return`.)
                (text.clone(), if body.vacuous_exit(exit) && !tested { Vec::new() } else { vec![PathQualifier::phrase(ew.text.clone(), ew.text.clone(), true)] })
            } else {
                if !clauses.is_empty() { clauses[0].text = format!("{}, {}", ew.text, lower_first(&clauses[0].text)); }
                (format!("{}, {}", ew.text, lower_first(&text)), Vec::new())
            };
            let full = format!("{}, {}", ew.text, lower_first(&text));
            let meta = LineMeta {
                loop_exit: ew.loop_exit, scope_here, scope_detail, exit_route: scope_here.then(|| (ew.text, name.to_owned())),
                states_drop, definite_drop_here, exit_core: Some(full), bare_temp_scope: is_temp && scope_detail == scope::ScopeDetail::Bare,
                qualifiers, clauses, ..Default::default()
            };
            (body_text, meta)
        };
        let empties: Vec<(String, LineMeta)> = match exit {
            Some([exit]) if split => group.iter().filter(|e| !e.effect.runs()).map(|e| {
                let et = exit_text(e);
                apply_exit(*exit, exit_words(*exit, e), tested(e), et.text, et.clauses, et.scope_here, et.scope_detail, et.drops, et.definite_drop_here && !et.has_drop_flag)
            }).collect(),
            _ => Vec::new(),
        };
        let mut on_this_path_body = None;
        let (text, line_meta) = match exit {
            Some([exit]) => apply_exit(*exit, exit_words(*exit, end), tested(end), text, exit_clauses, scope_here, scope_detail, states_drop, definite_drop_here),
            // (fx8: the cleanup of an exit written on another row.)
            _ => {
                let mut clauses = exit_clauses;
                let full = match end.site.and_then(|site| body.exit_positions.get(&site)).and_then(|(row, _)| match body.exits.get(row).map(Vec::as_slice) {
                    Some([exit]) => exit.path_words(*row),
                    _ => None,
                }) {
                    Some(path) => {
                        if !clauses.is_empty() { clauses[0].text = format!("{path}, {}", lower_first(&clauses[0].text)); }
                        format!("{path}, {}", lower_first(&text))
                    }
                    None => {
                        let body_low = lower_first(&text);
                        on_this_path_body = Some(body_low.clone());
                        if !clauses.is_empty() { clauses[0].text = format!("{ON_THIS_PATH}{}", lower_first(&clauses[0].text)); }
                        format!("{ON_THIS_PATH}{body_low}")
                    }
                };
                let trailing_note = on_this_path_body.is_some();
                (full, LineMeta { states_drop, definite_drop_here, trailing_note, clauses, ..Default::default() })
            }
        };
        let mut line_meta = line_meta;
        if line_meta.trailing_note && end.site.is_none() && matches!(end.effect, crate::facts::schema::ScopeDrop::ByPath | crate::facts::schema::ScopeDrop::Conditional) {
            let mut drops = body.model.drop_records.iter().filter(|d|
                d.route == crate::facts::schema::DropRoute::Normal && !d.at_reassign
                && d.place == *place && end.effect_locations.contains(&d.id.occurrence.at));
            if let (Some(drop), None, Some(fields)) = (drops.next(), drops.next(), text_claims::Binding::fields(place)) {
                line_meta.tokens.push(text_claims::Binding::Drop(drop.id.occurrence.at, fields).token(body, *local, name));
            }
        }
        let identity = scope_end_identity(&body.model, *local, end);
        let line_key = end.effect_locations.iter().map(|&at| { let (x, y) = body.model.exec_key(at); (x, y, 2) }).min();
        let end = original;
        if let Some(index) = dot {
            // (S5e: the note states the binding's scope end on this dot:
            // its statement carries the binding's `scope:<local>` tag,
            // which the contract check reads on the dot, `marks_from_svg`.)
            let mut line_meta = line_meta;
            if rctx.contract.enabled() { absorb_tokens(&mut line_meta.tokens, &[crate::facts::draw_model::sites::scope_stmt(body.function.body.index.as_u32(), *local)]); }
            append_drop_note_meta(&mut pending_dots, index, &text, &identity, line_key, line_meta);
            for (empty, emeta) in empties { append_drop_note_meta(&mut pending_dots, index, &empty, &identity, line_key, emeta); }
            let d = &pending_dots[index];
            scope_targets.push((*local, name.clone(), end.clone(), svg_rows.panel_line(SvgRow(d.row)).0, None));
        } else {
            let mut main_clause = MarginClause::new(MarginKind::Drop, text);
            main_clause.has_drop_flag = has_drop_flag;
            main_clause.meta = line_meta;
            main_clause.on_this_path_body = on_this_path_body;
            // (txfix19: homed by the column the place is drawn on, `b2` for
            // the scope end of `*b2`, a Box's payload, which has a column of
            // its own in the table but none drawn: by its own name the note
            // found no mark and went to another column's stroke.)
            let home = (0..=place.projection.len()).rev()
                .find_map(|n| body_cols.column_for_place(body.function.body, &PlaceId { local: place.local, projection: place.projection[..n].to_vec() }))
                .map(|r| r.name().clone()).unwrap_or_else(|| name.clone());
            let first_idx = push_scope_note(&mut scope_notes, end.row, home.clone(), main_clause, Some(&identity));
            for (empty, emeta) in empties {
                let mut ec = MarginClause::new(MarginKind::Drop, empty);
                ec.meta = emeta;
                push_scope_note(&mut scope_notes, end.row, home.clone(), ec, None);
            }
            // (The statement's own index: the drops it folds attach directly
            // to this MarginClause instead of a text-keyed map.)
            scope_targets.push((*local, name.clone(), end.clone(), svg_rows.panel_line(SvgRow(display_row)).0, Some((end.row, home, first_idx))));
        }
    }
    // cx-rv3-lfL K5: a staged residual drop whose source column has no
    // exit scope end at the `?` (its scope ended earlier on the row, `{
    // let s = …; Some(s) }, tail?`): stated on the column's dot on the
    // `?`'s row.
    for st in &body.staged_residuals {
        let key = (body.function.body.index, st.pos, st.source, st.column.clone());
        if stated_staged.borrow().sources.contains(&key) { continue; }
        let Some((display_row, _)) = y_of(st.pos.0) else { continue };
        let Some(index) = pending_dots.iter().position(|d| d.body == body.function.body.index && d.var == st.column
            && d.locals.contains(&st.source) && d.row == display_row) else { continue };
        let drops: Vec<_> = body.staged_drops(st).collect();
        if !drops.is_empty() && drops.iter().all(|d| pending_dots[index].identity.effects.contains(&d.id)) {
            stated_staged.borrow_mut().sources.insert(key);
            continue;
        }
        let lead = body.staged_lead(st.pos, &source_to_panel);
        let text = staged_drop_clause(&lead, &st.column, &st.kind, body.staged_temp_text(st).as_deref());
        let mut identity = MarkIdentity::default();
        for d in drops {
            identity.effect(d.id.clone());
            stated_staged.borrow_mut().effects.insert(d.id.clone());
        }
        append_drop_note(&mut pending_dots, index, &text, &identity, None);
        let d = &mut pending_dots[index];
        if !d.events.contains(&"owner_drop_if_try_returns") { d.events.push("owner_drop_if_try_returns"); }
        stated_staged.borrow_mut().sources.insert(key);
    }
    // One reconciliation path for named, projected and temporary drops.
    // The selected column is a compiler-place prefix; a hidden subject
    // gets its own statement note. No same-row variable lends identity.
    (scope_notes, scope_targets)
}

/// Stage 3b: turns undrawn `body.model.drop_records` (hidden fields, temporaries,
/// exit-only drops) into margin clauses on `scope_notes`.
fn collect_body_drop_record_notes(
    rs: &mut RenderState<'_>,
    body: &SingleBody,
    scope_targets: &ScopeTargets,
    mut scope_notes: &mut ScopeNotesMap,
) {
    let body_cols = &rs.body_cols;
    let mut pending_dots = &mut rs.pending_dots;
    let stated_cleanup = &rs.stated_cleanup;
    let stated_staged = &rs.stated_staged;
    let y_of = |line: usize| rs.display.get(&ModelRow(line)).map(|&SvgRow(row)| (row, get_y_axis_pos(row)));
    let push_scope_note = |notes: &mut ScopeNotesMap,
        row: usize, name: String, clause: MarginClause, id: Option<&MarkIdentity>| -> usize {
        let (clauses, identity) = notes.entry((row, name)).or_default();
        if let Some(id) = id { identity.extend(id); }
        let want = rendered_line(&clause.text, &clause.meta);
        if let Some(i) = clauses.iter().position(|c| rendered_line(&c.text, &c.meta) == want) {
            clauses[i].merge_from(clause);
            i
        } else {
            clauses.push(clause);
            clauses.len() - 1
        }
    };
    for drop in &body.model.drop_records {
        if drop.how == DropHow::NothingToDrop { continue; }
        // (cx-rv3-lfL K5: a staged temporary's residual drop, stated on
        // the dot of each column whose value it holds.)
        if drop.temporary && stated_staged.borrow().effects.contains(&drop.id) { continue; }
        // (Task A: the mark stating this drop carries its own effect.)
        let mut identity = MarkIdentity::default();
        identity.effect(drop.id.clone());
        let Some((display_row, _)) = y_of(drop.row) else { continue };
        // (A temporary's drop is its own place's: no column names it.)
        let column = |d: &&SingleDot| d.body == body.function.body.index
            && (drop.column.as_ref().is_some_and(|name| d.var == *name) || drop.temporary && drop.column.is_none())
            && d.locals.contains(&drop.place.local);
        // TEMP: the temporary's own dot already states this destructor
        // run, or (at a call that never returns) its cleanup.
        if pending_dots.iter().filter(column).any(|d| drop.temporary && d.identity.effects.contains(&drop.id)) { continue; }
        let own = |d: &SingleDot| d.drops.iter().any(|effect| effect.occurrence == drop.id.occurrence
                && effect.place.as_ref() == Some(&drop.place) && effect.route == drop.route)
            || d.at.contains(&drop.id.occurrence.at)
            || drop.id.occurrence.exit.is_some_and(|at| d.at.contains(&at));
        let dot = pending_dots.iter().position(|d| column(&d) && own(d))
            .or_else(|| drop.scope.as_ref().and_then(|end| pending_dots.iter().position(|d|
                column(&d) && d.stated_ends.contains(end))));
        // A RefMut guard's exact destructor occurrence is already folded
        // onto its RefCell explanation by the shared teaching model.
        if drop.temporary && drop.route != crate::facts::schema::DropRoute::Unwind {
            if let Some((name, row)) = body.teaching.guard_drops.get(&drop.id.occurrence.at) {
                if let Some(index) = pending_dots.iter().position(|d| d.body == body.function.body.index
                    && d.var == *name && Some(d.row) == y_of(*row).map(|p| p.0) && d.events.contains(&"temporary_drop")) {
                    pending_dots[index].identity.extend(&identity);
                    continue;
                }
            }
        }
        let normal = drop.route != crate::facts::schema::DropRoute::Unwind;
        // (A never-returning call's cleanup drop that the place's dot at
        // the call already states, `Ctx::dot`.)
        if pending_dots.iter().filter(|d| column(d)).any(|d| !normal && stated_cleanup.borrow().contains(&drop.id) && d.identity.effects.contains(&drop.id)) { continue; }
        let drop_key = Some({ let (x, y) = body.model.exec_key(drop.id.occurrence.at); (x, y, 0) });
        if let Some(index) = dot.filter(|_| normal) {
            // (bkfix 5: not where the dot, this drop's own, already says
            // the column's Box allocation is freed here, definitely.)
            // (rtfix1 F12: nor where its scope end already says what
            // this Box's drop does after a move out of it, "Its contents
            // were moved out earlier, so the Box doesn't drop them; only
            // its heap allocation is freed", "… so no field is dropped.
            // The Box's heap allocation is freed.")
            let stated_free = pending_dots[index].var == drop.label && pending_dots[index].lines.iter()
                .any(|l| l.starts_with("The Box's heap allocation") && l.ends_with(" is freed here")
                    || l.contains("only its heap allocation") || l.contains("The Box's heap allocation"));
            if drop.frees_box && !stated_free {
                let text = format!("On this path, any Box allocation still owned by {} is freed here", styled_name_html(&drop.label));
                let meta = LineMeta::trailing();
                append_drop_note_meta(&mut pending_dots, index, &text, &identity, drop_key, meta);
            }
            pending_dots[index].identity.extend(&identity);
            let d = &pending_dots[index];
            if drop.scope.as_ref().is_some_and(|end| d.stated_ends.contains(end))
                || d.drop && drop.how == DropHow::Drops && drop.column.as_deref() == Some(drop.label.as_str())
                || drop.at_reassign && drop.column.as_deref() == Some(drop.label.as_str()) && d.events.contains(&"owner_drop_at_reassign") {
                continue;
            }
        }
        // A containing scope note is a semantic G4 fold target too.
        if let Some((_, _, _, _, note_ref)) = normal.then(|| drop.scope.as_ref()).flatten().and_then(|end|
            scope_targets.iter().find(|(local, name, e, _, _)| *local == drop.place.local && drop.column.as_ref() == Some(name) && e == end)) {
            if let Some((note_row, note_name, idx)) = note_ref {
                if let Some((clauses, _)) = scope_notes.get_mut(&(*note_row, note_name.clone())) {
                    clauses[*idx].drops.push(drop.id.clone());
                }
            }
            continue;
        }
        // (1743: a drop on one exit's path that MIR files at the scope's
        // closing row, the `return` at L5's cleanup at the closing brace,
        // is stated where the column's own exit mark states it, at the
        // exit: not again at the brace.)
        if normal {
            let at = drop.id.occurrence.at;
            let exit_rows: BTreeSet<usize> = body.scope_ends.for_place(drop.place.local, drop.column.as_deref().unwrap_or_default()).iter()
                .filter(|end| end.effect_locations.contains(&at)).filter_map(|end| end.site)
                .filter_map(|site| body.exit_positions.get(&site).map(|(row, _)| *row)).collect();
            let stated = match exit_rows.iter().collect::<Vec<_>>().as_slice() {
                [row] if **row != drop.row => y_of(**row).and_then(|(exit_row, _)| pending_dots.iter()
                    .find(|d| column(d) && d.row == exit_row && d.drop && d.events.contains(&"exit_path_drop"))),
                _ => None,
            };
            if stated.is_some() { continue; }
        }
        let mut text = scope::drop_text(drop);
        let mut drop_has_flag = drop.flag && drop.how == DropHow::DropsIfInit;
        let drop_scope_here = false;
        let mut drop_is_unwind = !normal;
        if let Some((call, panics, checked)) = drop.id.occurrence.exit.filter(|_| !normal).and_then(|at| body.diverging.get(&at)) {
            let normal = crate::facts::draw_model::DropRecord { route: crate::facts::schema::DropRoute::Normal, ..drop.clone() };
            // (The whole value of a column: its scope ends with it.)
            let whole = drop.how == DropHow::Drops && body.model.column_places.contains(&drop.place);
            let rap = whole.then(|| body_cols.column_for_place(body.function.body, &drop.place).cloned()).flatten();
            let clause = match &rap {
                Some(rap) => {
                    let n = styled_name_html(rap.name());
                    // (txfix3 item 5: a drop as a panic unwinds is no end
                    // of scope.)
                    drop_has_flag = false;
                    format!("{n}'s {} is dropped here", noun(rap))
                }
                None => { let text = lower_first(&scope::drop_text(&normal)); text.strip_suffix('.').unwrap_or(&text).to_owned() }
            };
            if *panics && checked.is_none() {
                drop_is_unwind = false;
                text = panic_unwinds(body, Some(&drop.place), drop.row, &clause);
            } else if let (true, Some(verb)) = (*panics, checked) {
                // (A panic decided on its row, `assert!`: the row also goes
                // on normally, so this is a "might panic here" note, D41.)
                text = format!("If {} {verb}, then as the panic unwinds, {clause}.", styled_name_html(call));
            } else {
                text = format!("If {} panics, {clause} as the panic unwinds. If it never ends or ends the program, it is never dropped.", styled_name_html(call));
            }
        }
        let mut drop_loop_exit = None;
        let mut drop_on_this_path_body = None;
        let mut drop_qualifiers: Vec<PathQualifier> = Vec::new();
        if normal {
            match drop.id.occurrence.exit.and_then(|_| body.exits.get(&drop.row)).map(Vec::as_slice) {
                Some([Exit::Try]) => match body.drops.exit_position_of(drop.id.occurrence) {
                    Some((row, col)) => { let row = crate::row_space::shown_line(row); drop_qualifiers.push(PathQualifier::early_return(format!("L{row}:C{col}"), format!("On the early-return `?` at L{row}:C{col} path"), true, true)) }
                    None => drop_qualifiers.push(PathQualifier::early_return("", "On an early-return path through `?`", true, true)),
                },
                Some([exit]) => {
                    let ec = body.exit_condition(*exit, drop.row, body.drops.exit_position_of(drop.id.occurrence),
                        drop.row, &BTreeSet::from([drop.place.local]));
                    drop_loop_exit = ec.loop_exit;
                    if matches!(exit, Exit::Return) {
                        // (lv2 item 3: none on a sole `return`.)
                        if !body.vacuous_exit(*exit) { drop_qualifiers.push(PathQualifier::phrase(ec.text.clone(), ec.text, true)); }
                    } else {
                        text = format!("{}, {}", ec.text, lower_first(&text));
                    }
                }
                // (fx8: the cleanup of an exit written on another row: the
                // one exit whose scope end this drop's MIR location is.)
                _ => {
                    let at = drop.id.occurrence.at;
                    // (Only where every scope end that runs this drop is an exit's:
                    // a normal end sharing the cleanup makes the path no one exit's.)
                    let ends: Vec<_> = body.scope_ends.for_place(drop.place.local, drop.column.as_deref().unwrap_or_default()).iter()
                        .filter(|end| end.effect_locations.contains(&at)).collect();
                    let rows: BTreeSet<usize> = ends.iter().filter_map(|end| end.site)
                        .filter_map(|site| body.exit_positions.get(&site).map(|(row, _)| *row)).collect();
                    text = match rows.iter().collect::<Vec<_>>().as_slice().iter().filter(|_| ends.iter().all(|end| end.site.is_some())).copied().collect::<Vec<_>>().as_slice() {
                        [row] => match body.exits.get(row).map(Vec::as_slice) {
                            Some([exit]) => exit.path_words(**row),
                            _ => None,
                        },
                        _ => None,
                    }.map_or_else(|| {
                        let body_low = lower_first(&text);
                        drop_on_this_path_body = Some(body_low.clone());
                        format!("{ON_THIS_PATH}{body_low}")
                    }, |path| format!("{path}, {}", lower_first(&text)));
                }
            }
        }
        let drop_meta = LineMeta {
            loop_exit: drop_loop_exit,
            scope_here: drop_scope_here,
            scope_detail: if drop_scope_here { scope::ScopeDetail::WithSemicolon } else { scope::ScopeDetail::None },
            exit_route: None,
            bare_exit: None,
            states_drop: true,
            definite_drop_here: !drop_has_flag && !matches!(drop.how, DropHow::DropsRest | DropHow::DropsIfInit),
            exit_core: drop_loop_exit.map(|_| text.clone()),
            normal_scope_wrapped: false,
            panic_leg: false,
            unwind_note: drop_is_unwind,
            trailing_note: drop_on_this_path_body.is_some(),
            temp_dropped_by_creator: drop.temporary && body.temp_sources.contains_key(&drop.place.local),
            qualifiers: drop_qualifiers,
            ..Default::default()
        };
        // A never-returning call's cleanup is the path's only way on: its
        // drop belongs on the place's one dot on the call's row, if any.
        let certain = !normal && drop.id.occurrence.exit.and_then(|at| body.diverging.get(&at)).is_some_and(|(_, _, checked)| checked.is_none());
        // (D41: a cleanup only a possible panic reaches, `never()`'s, is an
        // unwind note, off unless `RV_UNWIND_NOTES=1`, on a dot as in
        // the margin.)
        if drop_is_unwind && !unwind_notes() { continue; }
        let row_dots: Vec<usize> = pending_dots.iter().enumerate().filter(|(_, d)| column(d) && d.row == display_row).map(|(i, _)| i).collect();
        if let (true, [index]) = (certain, row_dots.as_slice()) {
            let index = *index;
            append_drop_note_meta(&mut pending_dots, index, &text, &identity, drop_key, drop_meta);
            let d = &mut pending_dots[index];
            if !d.events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_drop")) {
                d.events.push("exit_path_drop");
            }
            continue;
        }
        // Cleanup text belongs to the initiating operation, never a later
        // normal scope dot. The route qualifier is mandatory.
        if let Some(index) = dot.filter(|_| normal) {
            append_drop_note_meta(&mut pending_dots, index, &text, &identity, drop_key, drop_meta);
        } else {
            // (txfix19: homed by the column it is drawn on, `b2` for a drop
            // of `*b2`: an undrawn column's name finds no mark, and the
            // statement went to another column's stroke across the row.)
            let name = drop.drawn_column.clone().or_else(|| drop.column.clone()).unwrap_or_default();
            let mut clause = MarginClause::new(MarginKind::Drop, text);
            clause.drops.push(drop.id.clone());
            clause.has_drop_flag = drop_has_flag;
            clause.meta = drop_meta;
            clause.on_this_path_body = drop_on_this_path_body;
            push_scope_note(&mut scope_notes, drop.row, name, clause, Some(&identity));
        }
    }
    // N2: a region that never runs with no stroke beside it: its note on
    // each column's dot on the row below it (else on the row above),
    // else on the fork dot on the row above it; with nothing drawn
    // there, in the margin on its last row.
}

/// Stage 3c: collects dead-region, partly-dead, loop, checked-join, floating-end,
/// exit-fold, unhomed transfer/arrow, closure-drop, never-initialized, end-inventory,
/// and wild-parameter entries into the body's row-keyed `MarginMap`.
fn collect_body_region_and_margin_entries(
    rs: &mut RenderState<'_>,
    body: &SingleBody,
    arrows: &ModelArrows,
    scope_notes: ScopeNotesMap,
) -> MarginMap {
    let bodies = rs.bodies;
    let vd = rs.vd;
    let svg_rows = rs.svg_rows;
    let source_to_panel = &rs.source_to_panel;
    let rctx = &*rs.rctx;
    let mut pending_dots = &mut rs.pending_dots;
    let exit_folds = &rs.exit_folds;
    let floating_ends = &rs.floating_ends;
    let noted_regions = &mut rs.noted_regions;
    let y_of = |line: usize| rs.display.get(&ModelRow(line)).map(|&SvgRow(row)| (row, get_y_axis_pos(row)));
    let mut scope_notes = scope_notes;
    let push_scope_note = |notes: &mut ScopeNotesMap,
        row: usize, name: String, clause: MarginClause, id: Option<&MarkIdentity>| -> usize {
        let (clauses, identity) = notes.entry((row, name)).or_default();
        if let Some(id) = id { identity.extend(id); }
        let want = rendered_line(&clause.text, &clause.meta);
        if let Some(i) = clauses.iter().position(|c| rendered_line(&c.text, &c.meta) == want) {
            clauses[i].merge_from(clause);
            i
        } else {
            clauses.push(clause);
            clauses.len() - 1
        }
    };
    for region in body.dead_regions.iter().filter(|r| !noted_regions.contains(&(body.function.body.index, r.rows))) {
        let (a, b) = region.rows;
        let within = region_owner(bodies, body, region);
        let (Some((exact, exact_clauses)), Some((below, _))) = (
            dead_region_note_clauses(region, &source_to_panel, true, within),
            dead_region_note_clauses(region, &source_to_panel, false, within),
        ) else { continue };
        let line = |d: &SingleDot| svg_rows.model_row(SvgRow(d.row)).0;
        let mut columns: BTreeMap<u64, (bool, usize)> = BTreeMap::new();
        for (i, d) in pending_dots.iter().enumerate().filter(|(_, d)| d.body == body.function.body.index) {
            let after = match line(d) { l if l == b + 1 => true, l if l + 1 == a => false, _ => continue };
            let e = columns.entry(d.hash).or_insert((after, i));
            if after && !e.0 { *e = (after, i); }
        }
        if columns.is_empty() {
            if let Some(i) = pending_dots.iter().position(|d| d.body == body.function.body.index && d.events.contains(&"branch") && line(d) + 1 == a) {
                columns.insert(pending_dots[i].hash, (false, i));
            }
        }
        for (after, i) in columns.into_values() {
            pending_dots[i].push_note_once(titles::DotNote::Other(if after { exact.clone() } else { below.clone() }));
        }
        if !pending_dots.iter().any(|d| d.body == body.function.body.index && d.notes.iter().any(|n| n.text() == exact || n.text() == below)) {
            let mut id = MarkIdentity::default();
            id.origin("unreachable_region");
            push_scope_note(
                &mut scope_notes,
                b,
                String::new(),
                MarginClause::new(MarginKind::Unreachable, exact).with_meta(LineMeta { clauses: exact_clauses, ..Default::default() }),
                Some(&id),
            );
        }
    }
    // lfI (K13): code that never runs on a row whose other code runs:
    // its note on each dot of that row in this function. (vfix8, D58.4:
    // a row with no dot, `if false { …; return; take(s); }` on one
    // line: a statement note of the row, which the placement below
    // homes on the row's other marks (a stroke across it), else on the
    // nearest mark of the function, "At L<n>: …".)
    for region in &body.partly_dead {
        let row = region.rows.0;
        let within = region_owner(bodies, body, region);
        let note = crate::svg_generator::hover_messages::note_partly_dead(source_to_panel.get(&row).copied(),
            dead_why(region.cause, &source_to_panel), within, &panel_runs(&region.unreachable, &source_to_panel));
        let mut homed = false;
        for d in pending_dots.iter_mut().filter(|d| d.body == body.function.body.index && svg_rows.model_row(SvgRow(d.row)).0 == row) {
            d.push_note_once(titles::DotNote::Other(note.clone()));
            homed = true;
        }
        if !homed {
            // (Placed off its row, it reads "At L<n>: some of the code
            // on this line never runs …".)
            let note = crate::svg_generator::hover_messages::note_partly_dead(None,
                dead_why(region.cause, &source_to_panel), within, &panel_runs(&region.unreachable, &source_to_panel));
            let mut id = MarkIdentity::default();
            id.origin("unreachable_region");
            push_scope_note(&mut scope_notes, row, String::new(), MarginClause::new(MarginKind::Unreachable, note), Some(&id));
        }
    }
    // A conditional loop can have an empty panel. Put its one-pass
    // explanation on the header when no dot can carry it. D58.4 keeps
    // unconditional silent loops without a note.
    for lp in &body.loop_notes {
        let inner = if lp.head + 1 < lp.end { (lp.head + 1, lp.end - 1) } else { (lp.head, lp.end) };
        if body.dead_regions.iter().any(|r| r.rows.0 <= inner.0 && inner.1 <= r.rows.1) { continue; }
        let line = |d: &SingleDot| svg_rows.model_row(SvgRow(d.row)).0;
        if pending_dots.iter().any(|d| d.body == body.function.body.index && (lp.head..=lp.end).contains(&line(d))) { continue; }
        if lp.always_enters && !body.dead_regions.iter().any(|r| lp.head <= r.rows.0 && r.rows.1 <= lp.end) {
            // (S5e: the contract check finds it draws nothing in the
            // final SVG, `homes_from_svg`.)
            continue;
        }
        let text = if lp.at_most_once && lp.always_enters {
            crate::svg_generator::hover_messages::approx_note_loop_once()
        } else {
            crate::svg_generator::hover_messages::approx_note_loop(lp.declares, lp.at_most_once)
        };
        let text = text.trim().trim_start_matches('(').trim_end_matches(')').to_owned();
        let mut id = MarkIdentity::default();
        id.origin("loop_note");
        push_scope_note(&mut scope_notes, lp.head, String::new(), MarginClause::new(MarginKind::Loop, text), Some(&id));
    }
    // A join only the borrow checker reaches, with nothing that never
    // runs drawn beside it: its note on each column's dot on its row,
    // else in the margin.
    for &(row, cause) in &body.checked_joins {
        let Some((display_row, _)) = y_of(row) else { continue };
        // (fubatch1 item 10: a row whose partly-dead note already says
        // its code never runs for the same reason, and that the borrow
        // checker still checks it: one sentence, not two that overlap.)
        if body.partly_dead.iter().any(|region| region.rows.0 == row && region.cause == cause) { continue; }
        let note = crate::svg_generator::hover_messages::note_checked_join(dead_why(cause, &source_to_panel));
        let mut columns: BTreeMap<u64, usize> = BTreeMap::new();
        for (i, d) in pending_dots.iter().enumerate().filter(|(_, d)| d.body == body.function.body.index && d.row == display_row) {
            columns.entry(d.hash).or_insert(i);
        }
        if columns.is_empty() {
            let mut id = MarkIdentity::default();
            id.origin("checked_join");
            push_scope_note(&mut scope_notes, row, String::new(), MarginClause::new(MarginKind::Checked, note.clone()), Some(&id));
        }
        for i in columns.into_values() { pending_dots[i].push_note_once(titles::DotNote::Other(note.clone())); }
    }
    // A statement note has no ownership stroke. Keep each named place's
    // identity and allocate margin space rather than overlapping a column.
    let mut margin: BTreeMap<usize, Vec<(String, Vec<MarginClause>, MarkIdentity)>> = BTreeMap::new();
    for (_, row, name, lines, identity) in floating_ends.iter().filter(|(ix, ..)| *ix == body.function.body.index) {
        let clauses = lines.iter().map(|(line, meta)| MarginClause::new(MarginKind::ScopeEnd, line.clone()).with_meta(meta.clone())).collect();
        margin.entry(*row).or_default().push((name.clone(), clauses, identity.clone()));
    }
    for ((row, name), (clauses, identity)) in scope_notes {
        margin.entry(row).or_default().push((name, clauses, identity));
    }
    // R2, R3 (lfD): what the left-out marks stated, once per exit, on
    // the exit row's marks: the return's own column's first (its
    // `Arrow::Return`), else D46's homes on the row. One clause names
    // every place whose scope the exit ends with nothing to drop.
    let folds: Vec<&ExitFold> = exit_folds.iter().filter(|f| f.body == body.function.body.index).collect();
    let mut scopes: BTreeMap<(usize, String), (Option<PathQualifier>, Vec<String>, MarkIdentity)> = BTreeMap::new();
    // (lv2 item 3: an exit fold is a `return`'s, D46; on a sole `return`,
    // the function's only way out, it is said with no condition.)
    let sole = body.vacuous_exit(Exit::Return);
    let exit_fold_clause = |cond: &str, qual: Option<PathQualifier>, body: String| -> MarginClause {
        if sole { return MarginClause::new(MarginKind::ExitFold, body); }
        match qual {
            Some(q) => MarginClause::new(MarginKind::ExitFold, body).with_meta(LineMeta::qual(q)),
            None => MarginClause::new(MarginKind::ExitFold, format!("{cond}, {body}")),
        }
    };
    for f in &folds {
        match &f.text {
            Some(text) => {
                let home = return_column(body, f.row).unwrap_or_else(|| f.name.clone());
                margin.entry(f.row).or_default().push((home, vec![exit_fold_clause(&f.cond, f.qual.clone(), text.clone())], f.identity.clone()));
            }
            None => {
                let (qual, names, identity) = scopes.entry((f.row, f.cond.clone())).or_default();
                if qual.is_none() { *qual = f.qual.clone(); }
                if !names.contains(&f.name) { names.push(f.name.clone()); }
                identity.extend(&f.identity);
            }
        }
    }
    for ((row, cond), (qual, names, identity)) in scopes {
        let styled: Vec<String> = names.iter().map(|n| styled_name_html(n)).collect();
        let (verb, nothing) = if styled.len() == 1 { ("goes", "it has nothing to drop") } else { ("go", "they have nothing to drop") };
        let body_text = format!("{} {verb} out of scope here; {nothing}", and_list(&styled));
        margin.entry(row).or_default().push((return_column(body, row).unwrap_or_default(), vec![exit_fold_clause(&cond, qual, body_text)], identity));
    }
    // One attachment mechanism for every transport: its exact dot, else
    // a statement note anchored at the actual MIR occurrence. A note
    // has no ownership stroke and never borrows a nearby column's identity.
    for (index, transfer) in body.model.transfers.iter().enumerate() {
        // (bkfix 4: the second hop of a value a staging temporary took,
        // "the value previously taken from size is returned to field
        // width of …", where the first hop already says it: "Copy from
        // size to field width of …", or, into a `for` loop, size's own
        // move or copy into the loop's iterator.)
        if transport_restated(body, transfer) { continue; }
        let with_occ = |text: String, mut meta: LineMeta| -> (String, LineMeta) {
            match transfer.occurrence {
                Some((line, col)) => {
                    let line = crate::row_space::shown_line(line);
                    let full = format!("At L{line}:C{col}: {}", rendered_line(&text, &meta));
                    let clauses = if meta.qualifiers.is_empty() && !meta.depending_on_path && meta.clauses.len() > 1 {
                        meta.clauses[0].text = format!("At L{line}:C{col}: {}", meta.clauses[0].text);
                        meta.clauses
                    } else { Vec::new() };
                    (full, LineMeta { clauses, ..Default::default() })
                }
                None => (text, meta),
            }
        };
        let (text, tmeta) = transfer_title_meta(body, transfer, &transfer.leg, None);
        // (A same-row occurrence among several is said where it is.)
        let (text, mut tmeta) = with_occ(text, tmeta);
        tmeta.transport = Some(index);
        let transfer_index = index;
        let targets: Vec<_> = pending_dots.iter().enumerate().filter(|(_, d)| d.body == body.function.body.index
            && d.locals.contains(&transfer.local) && d.var == transfer.column && d.at.contains(&transfer.at))
            .map(|(i, _)| i).collect();
        // (Task A: the clause stands for the transport's own fact effects.)
        let mut identity = MarkIdentity::default();
        for effect in &transfer.proof.effects { identity.effect(effect.clone()); }
        if identity.effects.is_empty() { identity.origin("value_transfer_without_effect_id"); }
        if targets.is_empty() {
            let mut clause = MarginClause::new(MarginKind::Transfer, text).with_meta(tmeta);
            clause.transfer = Some(index);
            // (S5e: its tag, kept when a clause of the same words absorbs
            // it, `merge_from`.)
            if rctx.contract.enabled() { absorb_tokens(&mut clause.meta.tokens, &[crate::facts::draw_model::sites::transport_stmt(body.function.body.index.as_u32(), transfer_index)]); }
            margin.entry(transfer.row).or_default().push((transfer.destination.clone(), vec![clause], identity));
        } else {
            for index in targets {
                // (On a dot whose boundary is said on an exit's path, D10,
                // its transport is that path's too.)
                let cond = pending_dots[index].exit_conditions.get(&transfer.at)
                    .or_else(|| unqualified(&tmeta).then(|| return_exit_condition(body, &pending_dots[index], transfer)).flatten());
                let (dtext, dmeta) = cond
                    .map_or_else(|| (text.clone(), tmeta.clone()), |cond| {
                        let (et, em) = transfer_title_meta(body, transfer, &transfer.leg, Some(cond));
                        with_occ(et, em)
                    });
                // (S5e: the clause carries the transport's tag, for the
                // contract check wherever it goes.)
                let mut dmeta = dmeta;
                if rctx.contract.enabled() { absorb_tokens(&mut dmeta.tokens, &[crate::facts::draw_model::sites::transport_stmt(body.function.body.index.as_u32(), transfer_index)]); }
                append_drop_note_meta(&mut pending_dots, index, &dtext, &identity, Some({ let (x, y) = body.model.exec_key(transfer.at); (x, y, 0) }), dmeta);
                carried_receipt_gives_value(&mut pending_dots[index], transfer);
            }
        }
    }
    // tr3 (D22): a `?`'s success value moved or copied on (`take(s,
    // bar()?)`, `return c()?`) is said on the `?`'s note, as the
    // construct written: never the desugaring's binding (`val`).
    let try_by_arrow = if rctx.contract.enabled() { try_transports_by_arrow(body) } else { Vec::new() };
    for (arrow_index, arrow) in body.model.arrows.iter().enumerate() {
        let (to, row, copy): (Option<&Endpoint>, usize, bool) = match arrow {
            Arrow::Move { to, row, .. } => (Some(to), *row, false),
            Arrow::Copy { to, row, .. } => (Some(to), *row, true),
            Arrow::Return { row, .. } => (None, *row, false),
            _ => continue,
        };
        let recs: Vec<_> = body.model.records_of(arrow).collect();
        let Some((written, payload, _, _, _)) = recs.iter().find_map(|r| r.source_place.as_ref()
            .filter(|p| p.projection.is_empty()).and_then(|p| body.try_payloads.get(&p.local))) else { continue };
        let copy = copy || recs.iter().any(|r| r.transfer_kind() == TransferKind::Copy);
        // (Into a call or to the caller, which have no dot of their
        // own; a binding's dot says what it receives, D28.)
        let into = match to {
            None => "to the caller".to_owned(),
            Some(t) if t.is_caller() => "to the caller".to_owned(),
            Some(t) if t.is_call() => format!("into {}", styled_name_html(&endpoint_shown(&body.model, t).unwrap_or_default())),
            _ => continue,
        };
        let mut identity = MarkIdentity::default();
        for r in &recs { if let Some(e) = &r.effect { identity.effect(e.clone()); } }
        if identity.effects.is_empty() { identity.origin("value_transfer_without_effect_id"); }
        let value = if *payload == "value" { format!("the value it takes out of {}", styled_name_html(written)) }
            else { format!("the {payload} of {}", styled_name_html(written)) };
        // A payload can be extracted before a later `?` aborts the
        // expression. Qualify receipt at the call or proven return store,
        // not at extraction. Only combine unanimous destinations.
        let stores: BTreeSet<_> = body.model.transfers.iter()
            .filter(|t| t.returned && recs.iter().any(|r| r.at == Some(t.at)))
            .filter_map(|t| t.proof.final_at).collect();
        let receipt = to.and_then(Endpoint::call_at).or_else(||
            (stores.len() == 1).then(|| *stores.first().unwrap()));
        let success = match receipt.and_then(|at| body.try_success.get(&at)) {
            Some(labels) if labels.len() > 1 => {
                let tests: Vec<_> = labels.iter().map(|l| format!("the {}", l.trim_start_matches("successful "))).collect();
                format!("If {} succeed", and_list(&tests))
            }
            _ => "If the `?` succeeds".to_owned(),
        };
        let text = match to {
            // (A copy goes in, the `?`'s value stays where it is.)
            _ if copy => {
                let receiver = match to {
                    None => "the caller".to_owned(),
                    Some(t) if t.is_caller() => "the caller".to_owned(),
                    Some(t) => styled_name_html(&endpoint_shown(&body.model, t).unwrap_or_default()),
                };
                format!("{success}, {receiver} receives a copy of {value}")
            }
            _ => format!("{success}, {value} is moved {into}"),
        };
        let success_local=recs.iter().find_map(|r| r.source_place.as_ref().filter(|p|body.try_payloads.contains_key(&p.local)));
        let custom=(*payload=="value" && !copy && to.is_none_or(Endpoint::is_caller)).then_some(success_local).flatten();
        let text=if custom.is_some(){
            format!("{success}, the output of applying `?` to {} is moved into the return value for the caller", styled_name_html(written))
        }else{text};
        let mut clause = MarginClause::new(MarginKind::Drop, text);
        if let (Some(reg),Some(p))=(&body.claims,custom) {
            let returns=body.flow.defs(rustc_middle::mir::RETURN_PLACE).filter(|a|body.flow.variant(*a).is_some());
            clause.meta.tokens.push(reg.flow(&body.model,FlowClaim::Derived{producer:None,to:0,relation:Relation::Success},
                p.local,returns,String::new(),&Leg::default()));
        }
        // (The census's transfer of that value into the call or to
        // the caller, by its fact effects: stated where this goes,
        // `try_transports`.)
        clause.try_receivers.extend(to.and_then(Endpoint::call_at));
        if let Some((_, tries)) = try_by_arrow.iter().find(|(i, _)| *i == arrow_index) { clause.tries = tries.clone(); }
        margin.entry(row).or_default().push(("the `?` operator".to_owned(), vec![clause], identity));
    }
    // F8 (cn2, D46.3): a closure body with no panel states its drops on
    // the closure expression's row, by D46's homes there; nothing claims
    // that the closure runs, and a drop only some paths run says which
    // (vfix1, `closure_drop_text`).
    for cd in &body.closure_drops {
        let mut identity = MarkIdentity::default();
        identity.effect(cd.effect.clone());
        let mut clause = MarginClause::new(MarginKind::Drop, cd.text.clone());
        clause.drops.push(cd.effect.clone());
        margin.entry(cd.row).or_default().push(("(closure)".to_owned(), vec![clause], identity));
    }
    // D53: a loan's end no mark stands for (no dot's or arrow's effect
    // identity carries it) is stated where D46's homes put a statement
    // on its row, of the column it is about first.
    let carried: BTreeSet<&EffectId> = pending_dots.iter().filter(|d| d.body == body.function.body.index).flat_map(|d| &d.identity.effects)
        .chain(folds.iter().flat_map(|f| &f.identity.effects)).collect();
    for item in body.model.transfer_inventory.iter().filter(|i| i.how == "end" && i.runs) {
        let token = effect_token(&item.id);
        if carried.contains(&item.id) || arrows.identities.values().any(|attrs| attrs.split(['"', ' ']).any(|t| t == token)) { continue; }
        let Some((column, text)) = d53_end_statement(body, &vd.state_table, item) else { continue };
        let mut identity = MarkIdentity::default();
        identity.effect(item.id.clone());
        let mut clause = MarginClause::new(MarginKind::TransferEnd, text);
        clause.ends.push(item.id.clone());
        margin.entry(item.row).or_default().push((column, vec![clause], identity));
    }
    // D46: a call's result passed straight into another call whose
    // mark isn't on its row (D43) takes the same homes as any other
    // statement on that row.
    for (ui, u) in arrows.unhomed.iter().enumerate().filter(|(_, u)| u.body == body.function.body.index) {
        // (A name of its own: it is no drop of a nameless temporary.)
        let mut clause = MarginClause::new(MarginKind::Result, u.title.clone());
        if let Some(q) = &u.qualifier { clause.meta.qualifiers.push(q.clone()); }
        if let (Some(reg),Arrow::Move{to:Endpoint::Temporary(dst),..})=(&body.claims,&u.arrow) {
            for record in body.model.records_of(&u.arrow) {
                if let (Some(&producer),Some(store))=(record.producer_at(),record.at) {
                    let producer=Some(flow_point(producer));
                    let to=dst.local.index();
                    let pred=if body.flow.indirect_store(store) { FlowClaim::Derived{producer,to,relation:Relation::Through} }
                        else { FlowClaim::Returned{producer,to} };
                    clause.meta.tokens.push(reg.flow(&body.model,pred,
                        dst.local,[store],String::new(),&Leg::default()));
                }
            }
        }
        clause.results.push(u.arrow.clone());
        clause.unhomed_indices.push(ui);
        margin.entry(u.row).or_default().push(("(call result)".to_owned(), vec![clause], MarkIdentity::default()));
    }
    // tr2: a `_` parameter's argument, which no column draws, is stated
    // on its signature's row (tagged `wild:<position>` for the census).
    for (position, text, event) in &body.wild_params {
        // (lfT, D75.5: about its `(parameter N)` column, homed on its mark.)
        let mut clause = MarginClause::new(MarginKind::Wild, text.clone());
        clause.wild = Some((*position, event));
        margin.entry(body.fn_line).or_default().push((crate::svg_generator::data::parameter_label(*position), vec![clause], MarkIdentity::default()));
    }
    margin
}

/// Inputs to Stage 3d2 (`find_clause_home`) describing a single margin clause to home.
struct ClauseHomeInput<'a> {
    body: &'a SingleBody,
    ix: rustc_hir::def_id::DefIndex,
    row: usize,
    display_row: usize,
    y: i64,
    line: usize,
    name: &'a str,
    drop_note: bool,
    dead_row: bool,
    exit_only: bool,
    text: &'a String,
    rendered: &'a str,
    transfer: &'a Option<usize>,
    clause: &'a MarginClause,
    temp_operands: &'a BTreeSet<rustc_middle::mir::Local>,
    named_text: &'a Option<String>,
    identity: &'a MarkIdentity,
    home_tokens: &'a [String],
}

/// Output of Stage 3d2 (`find_clause_home`): chosen home (if any), `no_home` flag,
/// and candidate column names (`about`) for unplaced reporting.
struct ClauseHomeResult {
    homed: Option<contract::Home>,
    no_home: bool,
    about: Vec<String>,
}

/// MIR execution-order key `(rpo_block, stmt_idx, phase)` for a `MarginClause`,
/// so margin clauses homed onto dots or call logos appear in true MIR execution
/// order rather than falling after scope exits or sorting alphabetically.
fn margin_clause_key(body: &SingleBody, clause: &MarginClause, identity: &MarkIdentity) -> Option<LineKey> {
    if let Some(t) = clause.transfer.and_then(|i| body.model.transfers.get(i)) {
        // For destination-side receipts (e.g. `(a, b, c) = (b, c, a);`), order by
        // the final store into the destination rather than the earlier source read.
        let loc = if !t.source_side { t.proof.final_at.unwrap_or(t.at) } else { t.at };
        let (x, y) = body.model.exec_key(loc);
        return Some((x, y, 0));
    }
    if !clause.ends.is_empty() {
        return clause.ends.iter().map(|e| {
            let (x, y) = body.model.exec_key(e.occurrence.at);
            (x, y, 1)
        }).min();
    }
    if !clause.drops.is_empty() {
        let phase = if clause.kind == MarginKind::ScopeEnd { 2 } else { 0 };
        return clause.drops.iter().map(|d| {
            let (x, y) = body.model.exec_key(d.occurrence.at);
            (x, y, phase)
        }).min();
    }
    if let Some(k) = clause.tries.iter().map(|t| {
        let (x, y) = body.model.exec_key(t.at);
        (x, y, 0)
    }).min() {
        return Some(k);
    }
    if !identity.effects.is_empty() {
        return identity.effects.iter().map(|e| {
            let (x, y) = body.model.exec_key(e.occurrence.at);
            let phase = match e.role {
                Fx::BorrowEnd | Fx::HoldEnd => 1,
                _ if clause.kind == MarginKind::ScopeEnd => 2,
                _ => 0,
            };
            (x, y, phase)
        }).min();
    }
    None
}

/// Stage 3d1: groups margin entries per row, computes clause contract tokens and
/// temporary-drop operands, calls `find_clause_home`, and pushes unplaced items
/// onto `unplaced` (recording contract coverage when homed).
fn place_body_margin_entries<'a>(
    rs: &mut RenderState<'a>,
    body: &'a SingleBody,
    arrows: &ModelArrows,
    logo_notes: &mut BTreeMap<usize, Vec<crate::svg_generator::svg_frontend::statement::LogoNote>>,
    unplaced: &mut Vec<Unplaced<'a>>,
    margin: MarginMap,
) {
    let svg_rows = rs.svg_rows;
    for (row, entries) in margin {
        // D25: a mark stands for an effect or an edge, never for a
        // spelling. Notes that state different fact effects keep their
        // own diamonds even when their destinations read alike (two
        // producers that spell a "caller" part the same); clauses of
        // one effect, and clauses with no effect of their own (an
        // argument passed to a call, a statement note), share the
        // diamond of their name.
        // (Each clause keeps the transport and structured metadata it states, D44/S4.)
        let mut grouped: BTreeMap<(String, Vec<EffectId>), (Vec<MarginClause>, Vec<usize>, MarkIdentity)> = BTreeMap::new();
        for (name, incoming, identity) in entries {
            let key = identity.effects.clone();
            let (clauses, transfers, merged) = grouped.entry((name, key)).or_default();
            for clause in incoming {
                transfers.extend(clause.transfer);
                let want = rendered_line(&clause.text, &clause.meta);
                if let Some(existing) = clauses.iter_mut().find(|c| rendered_line(&c.text, &c.meta) == want) {
                    existing.merge_from(clause);
                } else {
                    clauses.push(clause);
                }
            }
            merged.extend(&identity);
        }
        let Some((display_row, y)) = rs.y_of(row) else {
            continue;
        };
        // Order margin groups by their earliest MIR execution point first,
        // falling back to (name, effect_tokens) as a deterministic tiebreaker.
        let mut grouped: Vec<_> = grouped.into_iter().collect();
        grouped.sort_by_cached_key(|((name, _), (clauses, _, identity))| {
            let min_key = clauses.iter().filter_map(|c| margin_clause_key(body, c, identity)).min();
            (min_key.is_none(), min_key, name.clone(), identity.effect_tokens().join(" "))
        });
        for ((name, _), (clauses, transfers, identity)) in grouped.iter() {
            // D41: unwind notes are off by default; with RV_UNWIND_NOTES=1
            // they go where the rest of the note goes, below.
            // D44: no margin glyphs. D46: a statement goes on a mark of
            // its function on its row: of the column it is about first
            // (its transport's column, the field a struct literal's
            // operand is prepared for, the note's place, the columns a
            // call's result's producing call takes), else that column's
            // stroke across the row (a drop of a drawn column with no
            // mark there gets the column's own drop mark), else any mark
            // on the row; else the logo of a call on the row; else its
            // function's header, "At L<n>: …".
            let ix = body.function.body.index;
            let line = svg_rows.panel_line(SvgRow(display_row)).0;
            let drop_note = transfers.is_empty() && clauses.iter().all(|c| c.kind == MarginKind::Drop);
            // (A row that never runs, D15: what happens there happens only
            // in the borrow checker's view. It goes on that row's own
            // marks, which say so, or nowhere: never on a mark of code
            // that runs.)
            // (The region's own note, that its code never runs, is
            // homed as any note.)
            let dead_row = body.dead_regions.iter().any(|r| (r.rows.0..=r.rows.1).contains(&row));
            for clause in clauses {
                let text = &clause.text;
                let rendered = rendered_line(text, &clause.meta);
                let transfer = &clause.transfer;
                // (S5: what the statement states, wherever it goes: its
                // effects and a `_` parameter's `wild:<position>`. A dot
                // it is appended to tags it with that dot's effects.)
                let wild_tokens: Vec<String> = if rs.rctx.contract.enabled() { clause.wild.iter().map(|(p, _)| crate::facts::draw_model::sites::body_stmt(ix.as_u32(), &format!("wild:{p}"))).collect() } else { Vec::new() };
                // (And the drops and loan ends it states, wherever it goes.)
                // (S5e: and a transport's, a `?` value's and a call result's
                // tags, and a note's for its line: the census finds the
                // statement by them wherever it went.)
                let stated_tokens: Vec<String> = if rs.rctx.contract.enabled() {
                    let note = matches!(clause.kind, MarginKind::Unreachable | MarginKind::Loop | MarginKind::Checked)
                        .then(|| crate::facts::draw_model::sites::note_stmt(ix.as_u32(), clause.kind.as_str(), line));
                    clause.drops.iter().chain(&clause.ends)
                        .map(crate::facts::draw_model::sites::effect_stmt).chain(wild_tokens.iter().cloned())
                        .chain(clause.tries.iter().flat_map(|t| t.proof.effects.first()).map(|id| crate::facts::draw_model::sites::try_stmt(body.function.body.index.as_u32(), id)))
                        .chain(clause.transfer.map(|t| crate::facts::draw_model::sites::transport_stmt(body.function.body.index.as_u32(), t)))
                        .chain(clause.results.iter().filter_map(|a| crate::facts::draw_model::sites::result_stmt(body.function.body.index.as_u32(), &body.model.arrow_records, a)))
                        .chain(note).chain(clause.meta.tokens.iter().cloned()).collect()
                } else { Vec::new() };
                let home_tokens: Vec<String> = if rs.rctx.contract.enabled() {
                    let mut t: Vec<String> = identity.effects.iter().map(crate::facts::draw_model::sites::effect_stmt).collect();
                    // The logo reproduces this clause verbatim, so keep
                    // its own claims ranged. Subsumed claims stay lost.
                    for token in &stated_tokens {
                        if !t.contains(token) { t.push(token.clone()); }
                    }
                    t
                } else { clause.meta.tokens.iter().filter(|t| t.starts_with('@')).cloned().collect() };
                let mut clause = clause.clone();
                absorb_tokens(&mut clause.meta.tokens, &stated_tokens);
                // (Likewise a transport past a call that never returns.)
                if clause.meta.unwind_note && !unwind_notes() { continue; }
                // (lfS, R8, D58.4: a temporary's drop on the normal route
                // that says "On this path, …": its path named by the branch
                // that tells it apart (`temp_drop_paths`), on a mark of its
                // operands' columns, `z` for the `(z, 1)` of `if let (Some(c),
                // 0) = (z, 1)`, whose failed pattern drops the tuple. Never on
                // the mark of another path's column, c's on the matching path,
                // where "On this path" would name c's path, G3.)
                let temp_records: Vec<&crate::facts::draw_model::DropRecord> = clause.drops.iter()
                    .filter_map(|id| body.model.drop_records.iter().find(|d| d.id == *id)).collect();
                // (rgap: also one only an early exit runs, `ExitOnly`, the
                // argument temporary of `vec![s; count?]` that the `?`
                // drops: its text already names the exit's path.)
                use crate::facts::schema::DropRoute;
                let exit_only = !temp_records.is_empty() && temp_records.iter().all(|d| d.route == DropRoute::ExitOnly);
                let temp_operands: BTreeSet<rustc_middle::mir::Local> = if transfer.is_none() && !temp_records.is_empty()
                    && temp_records.iter().all(|d| d.temporary && matches!(d.route, DropRoute::Normal | DropRoute::ExitOnly)) {
                    temp_records.iter().flat_map(|d| body.temp_operands.get(&d.place.local).into_iter().flatten().copied()).collect()
                } else { BTreeSet::new() };
                // (Not again where lfL's K5 states that drop on the
                // operand's dot, "If the `?` here returns early, it drops
                // the resource moved from first into the temporary": a
                // value being built, `vec![first, next?]`; K5 marks that
                // dot `owner_drop_if_try_returns`.)
                // (There it keeps its earlier home: the drop census
                // reads this statement, which names the temporary.)
                let k5 = exit_only && rs.pending_dots.iter().any(|d| d.body == body.function.body.index && !d.dead
                    && Some(d.row) == rs.y_of(row).map(|p| p.0) && d.locals.iter().any(|l| temp_operands.contains(l))
                    && d.events.contains(&"owner_drop_if_try_returns"));
                let named_text: Option<String> = if exit_only && k5 { None }
                    else if exit_only && !temp_operands.is_empty() && clause.on_this_path_body.is_none() { Some(rendered.clone()) }
                    else { clause.on_this_path_body.as_deref().filter(|_| !temp_operands.is_empty()).and_then(|rest| {
                    let words: BTreeSet<Option<String>> = temp_records.iter().map(|d| body.temp_drop_paths.get(&d.id.occurrence.at).cloned().flatten()).collect();
                    match words.into_iter().collect::<Vec<_>>().as_slice() {
                        [Some(w)] if w.is_empty() => Some(upper_first(rest)),
                        [Some(w)] => Some(format!("{w}, {rest}")),
                        _ => None,
                    }
                }) };
                    let ClauseHomeResult { homed, no_home, about } = find_clause_home(
                        rs,
                        arrows,
                        logo_notes,
                        ClauseHomeInput {
                            body, ix, row, display_row, y, line, name, drop_note, dead_row,
                            exit_only, text, rendered: &rendered, transfer, clause: &clause,
                            temp_operands: &temp_operands, named_text: &named_text,
                            identity, home_tokens: &home_tokens,
                        },
                    );
                // (What it states, for the censuses wherever it goes.)
                let stated = Stated {
                    kind: clause.kind.as_str(),
                    drops: clause.drops.clone(),
                    results: clause.results.clone(),
                    wild: clause.wild,
                };
                // (The transport's receipt is on the mark that states
                // it, the census's target: D46 put it there.)
                // (A statement about a row that never runs with no mark of
                // that row is stated nowhere, N2.)
                let Some(homed) = homed else {
                    // (D58.1: no mark of its function on its row and no
                    // call's ƒ there: homed once every body's marks are
                    // placed, `unplaced`.)
                    if no_home {
                        let u_clauses = if clause.meta.qualifiers.is_empty() && !clause.meta.depending_on_path && clause.meta.clauses.len() > 1 {
                            clause.meta.clauses.clone()
                        } else { Vec::new() };
                        unplaced.push(Unplaced {
                            body, display_row, line, about,
                            text: rendered,
                            clauses: u_clauses,
                            on_this_path_body: clause.on_this_path_body.clone(),
                            transfer: *transfer, stated, tokens: stated_tokens.clone(),
                        });
                        continue;
                    }
                    continue;
                };
                let _ = homed;
            }
        }
    }
}

/// Stage 3d2: runs the home-finding cascade for one margin clause (temporary
/// operand dot -> candidate column dot -> staged branch-result dot -> dead-row dot ->
/// candidate column stroke -> drop-note dot -> nearest dot -> call logo).
/// txfix7 E: the value a `return` hands to the caller (its store into the
/// return place) is that `return`'s own: on a dot said on one `return`'s
/// path (D10), that path's condition, "If the function returns through the
/// `return` at L34", for "… the value computed from … is returned to the
/// caller".
/// A statement with no path of its own: neither an arm's ("On the If
/// path: x is returned", a value chosen inside the `return`, `return if d
/// { x } else { y }`) nor "depending on the path".
fn unqualified(meta: &LineMeta) -> bool { meta.qualifiers.is_empty() && !meta.depending_on_path }

fn return_exit_condition<'d>(body: &SingleBody, dot: &'d SingleDot, transfer: &crate::facts::draw_model::transfers::Transfer) -> Option<&'d String> {
    // (lv1 item 4: not where that `return` is the function's only way out:
    // it is reached unconditionally, and no other exit's path exists.)
    if !transfer.returned || body.sole_return { return None; }
    // (The dot's boundaries said on the exit's path, by location, and its
    // exit's own lines: its scope end there, `exit_route` / `bare_exit`.)
    let mut conds = dot.exit_conditions.values()
        .chain(dot.metas.iter().flat_map(|m| m.exit_route.iter().map(|(c, _)| c).chain(&m.bare_exit)))
        .filter(|c| c.contains("returns through the `return`"));
    let first = conds.next()?;
    conds.all(|c| c == first).then_some(first)
}

fn find_clause_home(
    rs: &mut RenderState<'_>,
    arrows: &ModelArrows,
    logo_notes: &mut BTreeMap<usize, Vec<crate::svg_generator::svg_frontend::statement::LogoNote>>,
    input: ClauseHomeInput<'_>,
) -> ClauseHomeResult {
    let ClauseHomeInput {
        body, ix, row, display_row, y, line, name, drop_note, dead_row,
        exit_only, text, rendered, transfer, clause, temp_operands, named_text, identity, home_tokens,
    } = input;
    let rendered = rendered.to_owned();
    let home_tokens = home_tokens.to_vec();
    // (NC14: the paths of the drops it states: never another arm's stroke.)
    let paths = StrokePaths::of(body, &clause.drops);
    let vd = rs.vd;
    let layout = rs.layout;
    let source_to_panel = &rs.source_to_panel;
    let col_lanes = &rs.col_lanes;
    let rctx = &*rs.rctx;
    let mut pending_dots = &mut rs.pending_dots;
    let mut pending_strokes = &mut rs.pending_strokes;
    let bottom = rs.bottom;
    let at_home = |elem: &'static str, var: &str| contract::Home {
        elem, var: crate::expr_visitor_utils::display_text(var), line, at: None, inside: None,
    };
    let clause_key = margin_clause_key(body, clause, identity);
    let mut no_home = false;
    let mut about: Vec<String> = Vec::new();
    let homed: Option<contract::Home> = 'place: {
    let ops = |d: &SingleDot| d.body == ix && !d.dead && d.locals.iter().any(|l| temp_operands.contains(l));
    // (Only where an operand's column has a mark in code that
    // runs, D58.4's home: `bar()?`'s operand, the `?`'s `val`,
    // has no column, and its drop stays where it was.)
    if let Some(said) = named_text.as_ref().filter(|_| pending_dots.iter().any(ops)) {
        if let Some(index) = pending_dots.iter().position(|d| ops(d) && d.row == display_row) {
            let var = pending_dots[index].var.clone();
            if exit_only && clause.on_this_path_body.is_none() {
                append_drop_note_meta(&mut pending_dots, index, text, identity, clause_key, clause.meta.clone());
            } else {
                append_drop_note(&mut pending_dots, index, said, identity, clause_key);
            }
            break 'place Some(at_home("dot", &var));
        }
        // (No mark of theirs on the row: D58.4's home, the
        // nearest mark of an operand's column, "At L<n>: …",
        // `unplaced`; never another column's mark of the row,
        // nor a mark no line reaches.)
        // (rgap: an exit-only drop, whose text names its exit's
        // path, keeps the row's other homes below.)
        if !exit_only {
            no_home = true;
            break 'place None;
        }
    }
    let mut candidates: Vec<String> = Vec::new();
    if let Some(transfer) = transfer.map(|t| &body.model.transfers[t]) {
        if !transfer.column.is_empty() { candidates.push(transfer.column.clone()); }
        // (d46r1: the column of the place it reads or borrows, `x.n`.)
        candidates.extend(transfer.input_column.clone());
        candidates.extend(body.model.constructions.iter().flat_map(|c| &c.prepared)
            .filter(|p| p.call == Some(transfer.at)).map(|p| p.column.clone()));
    }
    if let Some(n) = shown_column(name) { candidates.push(n); }
    // (d46r1: never the columns a call's result's producing call takes,
    // `bytes` for `bytes.iter().enumerate()`: the result is no value of
    // theirs. It goes on its call's ƒ, below.)
    candidates.dedup();
    let on_row = |d: &SingleDot| d.body == ix && d.row == display_row;
    // (Else the mark on the row of the place the transport
    // reads or writes, by its MIR local: `other` for `other.r`.)
    // (A transport's places: its own local, and the places its
    // proof reads: `other.r` passed to `println!` by reference.)
    let locals: Vec<rustc_middle::mir::Local> = transfer.map(|t| &body.model.transfers[t]).into_iter()
        .flat_map(|t| [Some(t.local), t.proof.source.as_ref().map(|p| p.local), t.proof.selected.as_ref().map(|p| p.local), t.input])
        .flatten()
        // (d46r1: a drop through a reference, of `(*r).name`'s previous
        // value: the reference's column, r, by the dropped place's local.)
        .chain(clause.drops.iter().filter_map(|id| body.model.drop_records.iter().find(|d| d.id == *id))
            .filter(|d| d.place.projection.contains(&crate::facts::schema::EndProjection::Deref)).map(|d| d.place.local))
        .collect();
    let own_local = locals.iter().find_map(|l| pending_dots.iter().position(|d| on_row(d) && d.locals.contains(l)));
    let home = candidates.iter().find_map(|c| pending_dots.iter().position(|d| on_row(d) && d.var == *c)).or(own_local);
    // (A reference passed to a macro, `println!("{}", other.r)`,
    // with no place of its own on the row: the mark of the
    // place the macro borrows there, `Arrow::Borrow` into it,
    // the one its transport names, else the one lender.)
    let home = home.or_else(|| {
        let t = transfer.map(|t| &body.model.transfers[t]).filter(|t| t.destination.ends_with('!'))?;
        let lenders: Vec<usize> = body.model.arrows.iter().filter_map(|a| match a {
            Arrow::Borrow { lender, holder, row: r, .. } if endpoint_callee(&body.model, holder) == Some(t.destination.as_str()) && *r == t.row =>
                endpoint_shown(&body.model, lender),
            _ => None,
        }).filter_map(|l| pending_dots.iter().position(|d| on_row(d) && d.var == l)).collect();
        // (The lender the transport names, by a whole word or a
        // field path of it: "a shared reference to s" names s,
        // never t through "to"; "… to p.a" names p.)
        let subject = t.source
            .strip_prefix("a shared reference to ")
            .or_else(|| t.source.strip_prefix("a mutable reference to "))
            .or_else(|| t.source.strip_prefix("A shared reference to "))
            .or_else(|| t.source.strip_prefix("A mutable reference to "))
            .unwrap_or(t.source.as_str());
        let names = |i: usize| subject.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
                .any(|w| w == pending_dots[i].var.as_str() || w.strip_prefix(pending_dots[i].var.as_str()).is_some_and(|rest| rest.starts_with('.')));
        // (d46r1: a call's result passed to the macro, "the Option
        // returned by v1_iter.next", is no value of a column's: it
        // goes on its call's ƒ, below, never on v1_iter's dot nor on
        // the one lender the result borrows from.)
        let result = t.producer.is_some();
        // (sp1 F6: nor by a word of its words, "the value returned by
        // alternatives" naming a column `value`: a call's result names no
        // lender, by MIR, `Transfer::producer`.)
        lenders.iter().copied().filter(|&i| !result && names(i)).max_by_key(|&i| pending_dots[i].var.len())
            .or((lenders.len() == 1 && !result).then(|| lenders[0]))
    });
    if let Some(index) = home {
        let var = pending_dots[index].var.clone();
        // (txfix7 E: a value returned to the caller, said on a mark said on
        // that `return`'s path, is said on that path too.)
        let on_exit = transfer.map(|t| &body.model.transfers[t]).filter(|t| t.occurrence.is_none())
            .filter(|_| unqualified(&clause.meta))
            .and_then(|t| return_exit_condition(body, &pending_dots[index], t).map(|cond| (t, cond.clone())));
        if let Some((t, cond)) = on_exit {
            let (et, mut em) = transfer_title_meta(body, t, &t.leg, Some(&cond));
            em.tokens.clone_from(&clause.meta.tokens);
            // (In the prefix form its scope end on that path has, "If the
            // function returns through the `return` at L25, the value …".)
            em.qualifiers = vec![PathQualifier::phrase(cond.clone(), cond, true)];
            append_drop_note_meta(&mut pending_dots, index, &et, identity, clause_key, em);
        } else {
            append_drop_note_meta(&mut pending_dots, index, text, identity, clause_key, clause.meta.clone());
        }
        if let Some(transfer) = transfer.map(|t| &body.model.transfers[t]) { carried_receipt_gives_value(&mut pending_dots[index], transfer); }
        break 'place Some(at_home("dot", &var));
    }
    // (lfS, R8, K9: an arm's value written into the
    // conditional's result temporary, a call's result with no
    // arrow, `String::from(..)` as the arm's value: the
    // destination's own branch-result mark on the arm's row,
    // as an arm's moved value has (`staged_branch_result`),
    // never another column's stroke. MIR stores it in the
    // destination after the branches join, whose mark says so.)
    if let Some(t) = transfer.filter(|t| body.model.branch_result_transfers.contains(t)).map(|t| &body.model.transfers[t]).filter(|_| !dead_row) {
        let model = pending_dots.iter().filter(|d| d.body == ix && !d.dead && d.var == t.destination)
            .min_by_key(|d| (d.row.abs_diff(display_row), d.x)).cloned();
        if let Some(mut dot) = model {
            dot.row = display_row;
            dot.y = y;
            dot.events = vec!["branch_result"];
            dot.lines = vec![text.clone()];
            dot.keys = vec![None];
            dot.metas = vec![clause.meta.clone()];
            dot.drop = false;
            dot.notes = Vec::new();
            dot.at = BTreeSet::from([t.at]);
            dot.stated_ends = Vec::new();
            dot.exit_conditions = BTreeMap::new();
            dot.drops = Vec::new();
            dot.identity = identity.clone(); dot.contract_mark = rctx.contract.enabled().then(|| contract::MarkHandle::Note { body: ix.as_u32() });
            let var = dot.var.clone();
            pending_dots.push(dot);
            break 'place Some(at_home("dot", &var));
        }
    }
    if dead_row && !matches!(clause.kind, MarginKind::Unreachable | MarginKind::Loop | MarginKind::Checked) {
        // (sp1 F6: a statement about a call that never returns, "the value
        // being prepared for v would receive the value returned by b", goes
        // on that call's own mark, by MIR location (`Transfer::producer`),
        // never on the row's first column, `flag`.)
        let producer = transfer.map(|t| &body.model.transfers[t]).and_then(|t| t.producer);
        // (First the called closure's own column on the row, `a()`'s a.)
        let callable = producer.and_then(|at| body.model.calls.get(&at)).and_then(|c| c.callable_place.as_ref()).map(|p| p.local);
        if let Some(index) = callable.and_then(|l| pending_dots.iter().position(|d| on_row(d) && !d.dead && d.locals.contains(&l))) {
            let var = pending_dots[index].var.clone();
            append_drop_note_meta(&mut pending_dots, index, text, identity, clause_key, clause.meta.clone());
            break 'place Some(at_home("dot", &var));
        }
        if let Some(&(_, r, id, _)) = producer.and_then(|at| arrows.logos.iter().find(|(b, r, _, sites)| *b == ix && *r == row
            && (sites.records.contains(&at) || sites.endpoint == Some(at)))) {
            let notes = logo_notes.entry(id).or_default();
            let text = upper_first(&rendered);
            match notes.iter_mut().find(|n| n.text == text) {
                Some(n) => absorb_tokens(&mut n.tokens, &home_tokens),
                None => notes.push(crate::svg_generator::svg_frontend::statement::LogoNote { text, off_row: false, tokens: home_tokens.clone(), sentence: false }),
            }
            let logo_line = source_to_panel.get(&r).copied().unwrap_or(r);
            break 'place Some(contract::Home { elem: "fn", var: String::new(), line: logo_line, at: None, inside: None });
        }
        let Some(index) = pending_dots.iter().enumerate().filter(|(_, d)| on_row(d)).min_by_key(|(_, d)| (crate::svg_generator::hover_messages::is_temporary_name(&d.var), d.x)).map(|(i, _)| i) else { break 'place None };
        let var = pending_dots[index].var.clone();
        append_drop_note_meta(&mut pending_dots, index, text, identity, clause_key, clause.meta.clone());
        break 'place Some(at_home("dot", &var));
    }
    // (The stroke of the transport's place, by its MIR local.)
    for l in &locals {
        for d in pending_dots.iter().filter(|d| d.body == ix && d.locals.contains(l)) {
            if !candidates.contains(&d.var) { candidates.push(d.var.clone()); }
        }
    }
    let body_drawn: Vec<(u64, &str)> = {
        let mut list: Vec<(u64, &str)> = vd.timelines.iter()
            .filter(|(h, t)| !t.resource_access_point.is_fn() && layout.contains_key(h)
                && vd.fn_source_lines.get(h).is_some_and(|s| s.body == body.function.body))
            .map(|(&h, t)| (h, t.resource_access_point.name().as_str()))
            .collect();
        list.sort_by_key(|&(h, name)| (name, h));
        list
    };
    if let Some((hash, column, (owner_key, is_member, x))) = candidates.iter().find_map(|c| {
        let hash = body_drawn.iter().rev().find(|(_, n)| *n == c.as_str())?.0;
        stroke_across(&pending_strokes, hash, display_row, &paths).map(|at| (hash, c.clone(), at))
    }) {
        // (A drop needs a visible mark: the column's own, there.)
        let model = pending_dots.iter().filter(|d| d.body == ix && d.var == column)
            .min_by_key(|d| (d.row as i64 - display_row as i64).abs()).cloned();
        // (B1: on the centre line of the stroke's lane, from the
        // column's layout: the stroke's x is its first rail's,
        // which on a hollow stroke is left of the centre.)
        let lane_x = col_lanes.get(&hash)
            .and_then(|lanes| lanes.iter().copied().min_by(|a, b| (*a as f64 - x).abs().total_cmp(&(*b as f64 - x).abs())));
        // (D41: an unwind note adds no mark, only tooltip text.)
        match model.zip(lane_x).filter(|_| drop_note && !clause.meta.unwind_note) {
            Some((mut dot, lane_x)) => {
                dot.row = display_row;
                dot.x = lane_x;
                dot.y = y;
                dot.owner_key = owner_key;
                dot.is_member = is_member;
                // (`node.next = None` through a Box: the assignment drops
                // the old value, and nothing leaves.)
                let replaced = crate::text_oracle::v2::enabled() && !clause.drops.is_empty()
                    && clause.drops.iter().all(|id| id.occurrence.exit.is_none()
                        && body.model.drop_records.iter().any(|d| d.id == *id && d.at_reassign));
                dot.events = vec![if replaced { "owner_drop_at_reassign" } else { "exit_path_drop" }];
                dot.lines = vec![text.clone()];
                dot.keys = vec![None];
                dot.metas = vec![clause.meta.clone()];
                dot.drop = !clause.has_drop_flag;
                dot.notes = Vec::new();
                dot.at = BTreeSet::new();
                dot.stated_ends = Vec::new();
                dot.exit_conditions = BTreeMap::new();
                dot.drops = Vec::new();
                dot.identity = identity.clone(); dot.contract_mark = rctx.contract.enabled().then(|| contract::MarkHandle::Note { body: ix.as_u32() });
                pending_dots.push(dot);
                break 'place Some(at_home("dot", &column));
            }
            // (D41: an unwind note on a stroke, which spans rows,
            // names its row, as any statement there, D46.1.)
            None => {
                let cs: &[Clause] = if clause.meta.qualifiers.is_empty() { &clause.meta.clauses } else { &[] };
                add_stroke_note(&mut pending_strokes, hash, display_row, line, &rendered, cs, &home_tokens, rctx.contract.enabled(), &paths);
            }
        }
        break 'place Some(at_home("line", &column));
    }
    let own = transfer.map(|t| &body.model.transfers[t]);
    let results: Vec<&UnhomedResult> = clause.unhomed_indices.iter().map(|&ui| &arrows.unhomed[ui]).collect();
    let producers: BTreeSet<Location> = own.and_then(|t| t.producer.clone()).into_iter()
        .chain(results.iter().flat_map(|u| u.producers.iter().cloned())).collect();
    let receivers: BTreeSet<Location> = own.filter(|t| t.how == "argument").map(|t| t.at).into_iter()
        .chain(clause.try_receivers.iter().copied()).chain(results.iter().flat_map(|u| u.receivers.iter().copied())).collect();
    let calls: BTreeSet<Location> = own.map(|t| t.at).into_iter()
        .chain(producers.iter().cloned()).chain(receivers.iter().cloned()).collect();
    // (sp1 F6, d46r1: a call icon drawn on another column, a reference
    // that column passes into the call, is that column's mark: a
    // statement about some other value, `lit(..)`'s result passed to
    // `println!` beside `r`, never goes there; it takes the call's own
    // ƒ, below.)
    // (The icon of the call that produces the value is that call's mark,
    // "The IterMut returned by v.iter_mut …" on v's `iter_mut` icon: only
    // a call receiving the value, beside the column's own argument, isn't.)
    let subjects = candidates.clone();
    // (And the call whose result a dropped temporary holds, by its
    // destination: `cell.borrow()`'s drop on cell's `borrow` icon.)
    let made_here: BTreeSet<Location> = producers.iter().copied()
        .chain(clause.drops.iter().filter_map(|id| body.model.drop_records.iter().find(|d| d.id == *id))
            .filter(|d| d.temporary && d.place.projection.is_empty())
            .flat_map(|d| body.call_destinations.iter().filter(move |(_, l)| **l == d.place.local).map(|(at, _)| *at)))
        .collect();
    let foreign = move |sites: &LogoSites| sites.column.as_ref().is_some_and(|c| !subjects.contains(c))
        && sites.records.is_disjoint(&made_here) && !sites.endpoint.is_some_and(|e| made_here.contains(&e));
    let logos: Vec<_> = arrows.logos.iter().filter(|(b, r, _, sites)| *b == ix && *r == row && !foreign(sites)).collect();
    // (A statement on a call's ƒ, D46.4: off its row it reads "At L<n>: …".)
    let home_on_logo = |logo_notes: &mut BTreeMap<usize, Vec<crate::svg_generator::svg_frontend::statement::LogoNote>>, (logo_row, id): (usize, usize), sentence: bool| {
        let notes = logo_notes.entry(id).or_default();
        let logo_line = source_to_panel.get(&logo_row).copied().unwrap_or(logo_row);
        let at_line = format!("At L{line}:");
        let (text, at) = if logo_row == row { (upper_first(&rendered), None) }
            else if rendered.starts_with(&at_line) { (rendered.clone(), Some(line)) }
            else { (format!("{at_line} {}", lower_first(&rendered)), Some(line)) };
        match notes.iter_mut().find(|n| n.text == text) {
            Some(n) => absorb_tokens(&mut n.tokens, &home_tokens),
            None => notes.push(crate::svg_generator::svg_frontend::statement::LogoNote { text, off_row: at.is_some(), tokens: home_tokens.clone(), sentence }),
        }
        contract::Home { elem: "fn", var: String::new(), line: logo_line, at, inside: None }
    };
    // home1 (D46 narrowed): with no mark of the column the statement is
    // about on its row, never another column's mark first. (1) A
    // statement of what a call does, a value passed into it or a call's
    // result handed to another call, goes on that call's ƒ on the row.
    // (2) Else a statement about a drawn column gets a mark of its own on
    // that column at the row, `note`: 1909's clause about the `s` being
    // prepared at L7 goes on s's column, never on tp's. (3) A statement
    // whose subject has no column (or one (2) leaves out, below) takes
    // D46's other homes: any mark on the row, a stroke, a call's ƒ, the
    // header.
    let call_effect = own.is_some_and(|t| t.how == "argument") || clause.kind == MarginKind::Result;
    if call_effect {
        if let Some(&&(_, r, id, _)) = logos.iter().find(|(_, _, _, at)| !at.records.is_disjoint(&calls)) {
            break 'place Some(home_on_logo(logo_notes, (r, id), false));
        }
    }
    // (A drop of another place is no clause of a neighbour's
    // dot, which states its own lend or fork: it goes on a
    // stroke across the row first.)
    let any_stroke = |strokes: &[PendingStroke]| body_drawn.iter()
        .find(|&&(hash, _)| stroke_across(strokes, hash, display_row, &paths).is_some())
        .map(|&(hash, c)| (hash, c.to_owned()));
    // D46.4: with no mark of the function on the row, the ƒ of a
    // call on the row, the statement's own call first; else its
    // producing call's ƒ, and where that call has none and took
    // its input straight from another call, that call's, back
    // along the chain (by MIR location); else its receiving
    // call's on another row. Only an ƒ the drawing has (lfG1,
    // the D46.4 correction: no new ƒ in a margin or an empty
    // panel). Off its row it reads "At L<n>: …".
    // Never a mark of another function: with none, the
    // statement has no home, and the census lists it
    // (`no_home`).
    let row_logo = logos.iter().find(|(_, _, _, at)| !at.records.is_disjoint(&calls)).or(logos.first()).map(|&&(_, r, id, _)| (r, id));
    // (A call's ƒ: the logo of an arrow it gives or takes,
    // nearest the row.)
    let mark_of = |calls: &BTreeSet<Location>| arrows.logos.iter().filter(|(b, _, _, at)| *b == ix && !foreign(at) && !at.records.is_disjoint(calls))
        .min_by_key(|(_, r, _, _)| (r.abs_diff(row), *r)).map(|&(_, r, id, _)| (r, id));
    let producing = || {
        let mut at = producers.clone();
        for _ in 0..8 {
            if let Some(found) = mark_of(&at) { return Some(found); }
            let next: BTreeSet<Location> = arrows.handoffs.iter().filter(|(b, _, into)| *b == ix && !into.is_disjoint(&at))
                .flat_map(|(_, from, _)| from.iter().cloned()).collect();
            if next.is_empty() || next == at { break; }
            at = next;
        }
        None
    };
    // (D46.4 correction, lfG1: only an ƒ the drawing already
    // has, one rv3 draws; never a new one in the margin or in an
    // empty panel. With none, the statement has no home and the
    // census lists it.)
    // (bkfix 16, Book c9_05: a call's result handed on,
    // `return Err(String::from(..))`, goes on that call's own
    // ƒ on the row before any unrelated stroke across it.)
    let own_logo = own.filter(|t| t.producer.is_some()).and_then(|_| logos.iter().find(|(_, _, _, at)| !at.records.is_disjoint(&producers)).map(|&&(_, r, id, _)| (r, id)));
    // (D41: an unwind note adds no mark; a row that never runs keeps its
    // own homes, above. Only where the homes below would put it on
    // another column's mark, or nowhere: a statement they put on a call's
    // ƒ keeps it. Nor an exit's scope end or drop of a column with no
    // line there, lfF: its line ended at a move or its last use, and a
    // mark of it would float below that end; it keeps D46's homes below,
    // which say which place they are about.)
    let other_mark = pending_dots.iter().any(|d| on_row(d))
        || any_stroke(&pending_strokes).is_some() && (drop_note || own_logo.is_none());
    let logo_home = || own_logo.or(row_logo).or_else(&producing).or_else(|| mark_of(&receivers));
    // (A transport's store goes into the place it writes, by its MIR
    // local (or its producing call's destination), or into the locals that
    // value is moved into on the same row,
    // `moved_into`: where one has a mark on the row, the temporary that
    // holds the value being prepared for a binding (`match Some(make())`:
    // `_2 = make()`, `_1 = Some(move _2)`, `_1` the scrutinee temporary,
    // for the `r` its pattern binds), the statement is about that mark.)
    // (Where a call produces the value, the call's destination is where
    // it is first prepared: `_2 = make()`.)
    let mut stored: Vec<rustc_middle::mir::Local> = own.and_then(|t| t.proof.store.as_ref()).map(|p| p.local).into_iter()
        .chain(own.and_then(|t| t.producer).and_then(|at| body.call_destinations.get(&at).copied())).collect();
    let mut next = 0;
    while next < stored.len() && stored.len() < 16 {
        let from = stored[next];
        next += 1;
        for &(into, r) in body.moved_into.get(&from).into_iter().flatten() {
            if r == row && !stored.contains(&into) { stored.push(into); }
        }
    }
    if let Some(index) = stored.iter().find_map(|l| pending_dots.iter().position(|d| on_row(d) && !d.dead && d.locals.contains(l))) {
        let var = pending_dots[index].var.clone();
        append_drop_note_meta(&mut pending_dots, index, text, identity, clause_key, clause.meta.clone());
        break 'place Some(at_home("dot", &var));
    }
    let subject = candidates.iter().find(|c| body_drawn.iter().any(|(_, n)| *n == c.as_str())).cloned()
        .filter(|_| !clause.meta.unwind_note && !dead_row && !drop_note && clause.kind != MarginKind::ScopeEnd
            && (other_mark || logo_home().is_none()));
    if let Some(column) = subject {
        let model = pending_dots.iter().filter(|d| d.body == ix && !d.dead && d.var == column)
            .min_by_key(|d| (d.row.abs_diff(display_row), d.x)).cloned();
        if let Some(mut dot) = model {
            dot.row = display_row;
            dot.y = y;
            dot.events = vec!["note"];
            dot.lines = vec![text.clone()];
            dot.keys = vec![None];
            dot.metas = vec![clause.meta.clone()];
            dot.drop = false;
            dot.notes = Vec::new();
            dot.at = BTreeSet::new();
            dot.stated_ends = Vec::new();
            dot.exit_conditions = BTreeMap::new();
            dot.drops = Vec::new();
            dot.identity = identity.clone(); dot.contract_mark = rctx.contract.enabled().then(|| contract::MarkHandle::Note { body: ix.as_u32() });
            pending_dots.push(dot);
            break 'place Some(at_home("dot", &column));
        }
    }
    // d46r1 (maintainer, 12-12): a statement whose subject has no column of
    // its own never sits on another column's mark. A call's result or
    // argument goes on the ƒ of the call that produces or receives the
    // value (by MIR location: its own calls only, never another call's ƒ
    // along the chain its input came through); a value returned to the
    // caller goes on that return's ƒ. Where the drawing has no such mark,
    // the statement gets one of its own (`OwnMark`): its call's ƒ, or a
    // return mark, in the gutter on its row.
    let returned = own.is_some_and(|t| t.returned);
    // (A drop of a call's result held in a temporary, `cell.borrow()`'s:
    // that call's, by the temporary's local, the call's destination.)
    let temps: Vec<&crate::facts::draw_model::DropRecord> = clause.drops.iter()
        .filter_map(|id| body.model.drop_records.iter().find(|d| d.id == *id)).collect();
    let made: BTreeSet<Location> = if drop_note && !temps.is_empty() && temps.len() == clause.drops.len()
        && temps.iter().all(|d| d.temporary && d.place.projection.is_empty()) {
        body.call_destinations.iter().filter(|(_, l)| temps.iter().any(|d| d.place.local == **l)).map(|(at, _)| *at).collect()
    } else { BTreeSet::new() };
    let made: BTreeSet<Location> = made.into_iter().chain(own.and_then(|t| t.made_by)).collect();
    let producers: BTreeSet<Location> = producers.iter().chain(&made).copied().collect();
    let calls: BTreeSet<Location> = calls.iter().chain(&made).copied().collect();
    // (sp1 F6: the end of a loan of a place with no column, `q` under
    // `// rustviz: skip` in `q.push('x')`, "ends when push returns": the
    // call whose return ends it, by the end effect's MIR location, is
    // its own mark, never another column's stroke.)
    // (Only a loan whose lender, by borrowck's `lender_local`, no column of
    // the body draws: `p.0`'s end stays with p's.)
    let lender_drawn = clause.ends.iter().any(|e| match &e.slot {
        crate::facts::draw_model::EffectSlot::Loan(id) => vd.state_table.loan(body.function, id.loan)
            .and_then(|info| info.lender_local).is_none_or(|l| pending_dots.iter().any(|d| d.body == ix && d.locals.contains(&l))),
        _ => true,
    });
    let subject_drawn = lender_drawn || candidates.iter().any(|c| body_drawn.iter().any(|(_, n)| *n == c.as_str()));
    let end_calls: BTreeSet<Location> = if own.is_none() && !subject_drawn && !drop_note && !clause.ends.is_empty() {
        clause.ends.iter().map(|e| e.occurrence.at)
            .filter(|at| body.model.calls.contains_key(at)).collect()
    } else { BTreeSet::new() };
    let receivers: BTreeSet<Location> = receivers.iter().chain(&end_calls).copied().collect();
    let calls: BTreeSet<Location> = calls.iter().chain(&end_calls).copied().collect();
    let call_stmt = !returned && (!producers.is_empty() || !receivers.is_empty());
    // (Not a statement about a value a column holds, `&*m` returned or
    // `&animals` passed: it is that column's, above; by MIR flow,
    // `Transfer::input`.)
    let column_subject = own.is_some_and(|t| t.input.is_some());
    if (returned || call_stmt) && !column_subject && !clause.meta.unwind_note {
        // (One call by MIR location; a macro's calls are its
        // invocation's, `macro_sites`: one `println!`.)
        let canon = |set: &BTreeSet<Location>| -> BTreeSet<Location> { set.iter().map(|a| *body.model.macro_sites.get(a).unwrap_or(a)).collect() };
        let same = |a: &BTreeSet<Location>, b: &BTreeSet<Location>| !a.is_disjoint(b) || !canon(a).is_disjoint(&canon(b));
        // (Its ƒ on the row, else the nearest one.)
        let mine = |at: &BTreeSet<Location>, only_returns: bool| arrows.logos.iter()
            .filter(|(b, _, id, l)| *b == ix && !foreign(l) && same(&l.records, at) && (!only_returns || arrows.returns.contains(id)))
            .min_by_key(|(_, r, _, _)| (r.abs_diff(row), *r)).map(|&(_, r, id, _)| (r, id));
        // (A value returned: only the ƒ of its call's result handed to
        // the caller, that return's own mark; never the ƒ of an operand
        // going into the call that computes it, x's into `x + 1`.)
        let found = if returned { mine(&producers, true).filter(|(r, _)| *r == row) }
            else { mine(&calls, false).filter(|(r, _)| *r == row).or_else(|| mine(&receivers, false)).or_else(|| mine(&producers, false)) };
        // (On a ƒ the drawing has, as D43/D46.4 say a call's statements
        // there: "callee: …".)
        if let Some(found) = found {
            break 'place Some(home_on_logo(logo_notes, found, false));
        }
        // (A value returned that a column's arrow to the caller carries,
        // by the MIR location of its store into the return place: that
        // arrow, `&v[0]`'s with `v>caller`.)
        let stored: BTreeSet<Location> = own.map(|t| t.at).into_iter().collect();
        if let Some((r, id, var)) = arrows.caller_arrows.iter().filter(|(b, r, _, ats, _)| returned && *b == ix && *r == row && !ats.is_disjoint(&stored))
            .map(|(_, r, id, _, var)| (*r, *id, var.clone())).next() {
            let home = home_on_logo(logo_notes, (r, id), true);
            break 'place Some(contract::Home { elem: "arrow", var: crate::expr_visitor_utils::display_text(&var), ..home });
        }
        // (The call the ƒ stands for: the receiving call the student
        // wrote, else the producing one; a construct's own call, the
        // `for` loop's `into_iter`, only if there is no other.)
        let written = |at: &&Location| body.model.calls.get(*at).is_some_and(|c| c.protocol.is_none());
        let (receivers, producers) = (canon(&receivers), canon(&producers));
        let call = if returned { None } else {
            receivers.iter().find(written).or_else(|| producers.iter().find(written))
                .or_else(|| receivers.first()).or_else(|| producers.first()).copied()
        };
        // Before adding a gutter ƒ, check the resolved arrow endpoints
        // for this invocation. Keep the record-based homes above: the
        // hand-off may already be stated on its other call's mark.
        if let Some(at) = call {
            let existing = arrows.logos.iter().filter(|(b, _, _, sites)| *b == ix && !foreign(sites)
                && sites.endpoint.is_some_and(|a| *body.model.macro_sites.get(&a).unwrap_or(&a) == at))
                .min_by_key(|(_, r, _, _)| (r.abs_diff(row), *r));
            if let Some(&(_, r, id, _)) = existing {
                break 'place Some(home_on_logo(logo_notes, (r, id), false));
            }
        }
        let info = call.and_then(|at| body.model.calls.get(&at));
        // (Only in a function that draws: one that draws nothing keeps
        // D58.4's homes, implied by its caller's mark, never a new glyph
        // in an empty panel. Elsewhere the fallbacks, on the row or D58.1's
        // nearest mark of the function, would put it on another column's
        // mark.)
        let misplaced = pending_dots.iter().any(|d| d.body == ix && !d.dead);
        if misplaced && (returned || info.is_some()) {
            // A multiline call can receive an argument and hand on
            // its result on different rows. Only return marks (no
            // call identity) need the display row to distinguish them.
            let returned_index = transfer.filter(|_| returned && call.is_none() && crate::text_oracle::v2::enabled());
            let existing = rs.own_marks.iter_mut()
                .find(|(b, at, _, m, _)| *b == ix && *at == call && (call.is_some() || m.row == display_row))
                .map(|(_, _, source, m, id)| {
                    id.extend(identity);
                    id.v2_returns.extend(returned_index);
                    (*source, m.id)
                });
            let logo = existing.unwrap_or_else(|| {
                let id = crate::svg_generator::svg_frontend::statement::OWN_MARK_BASE + rs.own_marks.len();
                let kind = match (info, call) {
                    (Some(c), Some(at)) => {
                        // (The callee's own function, as the arrow pass
                        // finds it for its logos: its colour and title.)
                        let def_key = |d: rustc_hir::def_id::DefId| (d.krate.as_u32(), d.index.as_u32());
                        let rc = body.model.rc_calls.get(&at).copied();
                        let rap = if c.is_macro { c.macro_def.and_then(|d| vd.macro_raps.get(&def_key(d))) } else {
                            vd.call_raps.get(&(def_key(body.function.body), at, c.operator)).or_else(|| c.callee.and_then(|d|
                                [false, true].iter().find_map(|m| vd.callee_raps.get(&(def_key(d), c.operator, rc, *m)))))
                        };
                        // (A construct's own call, `branch` of a `?` or
                        // `into_iter` of a `for`: named as the construct, as
                        // its statements name it.)
                        let construct = match c.protocol {
                            Some("try") => Some(format!("The {} operator", styled_name_html("?"))),
                            Some("for-loop") => Some(format!("The {} loop", styled_name_html("for"))),
                            _ => None,
                        };
                        let (title, hash) = match rap {
                            Some(ResourceAccessPoint::Function(f)) => (crate::svg_generator::hover_messages::function_logo_title(f), f.hash),
                            _ => {
                                let styled = styled_name_html(&c.name);
                                (if c.operator { format!("The {styled} operator") } else { styled },
                                 vd.timelines.keys().chain(vd.call_raps.values().chain(vd.callee_raps.values()).chain(vd.macro_raps.values()).map(|f| f.hash())).copied().max().unwrap_or(0) + 1)
                            }
                        };
                        crate::svg_generator::svg_frontend::statement::OwnMarkKind::Call { name: c.name.clone(), title: construct.unwrap_or(title), hash }
                    }
                    _ => crate::svg_generator::svg_frontend::statement::OwnMarkKind::Return,
                };
                let mut identity = identity.clone();
                identity.v2_returns.extend(returned_index);
                rs.own_marks.push((ix, call, row, crate::svg_generator::svg_frontend::statement::OwnMark { id, row: display_row, kind, identity: String::new() }, identity));
                (row, id)
            });
            let home = home_on_logo(logo_notes, logo, true);
            break 'place Some(if returned { contract::Home { elem: "arrow", var: "return".to_owned(), ..home } } else { home });
        }
    }
    // (bkfix 16: a temporary's drop with no column of its own,
    // `vec![2, 3, 4]` in `assert_eq!(v2, vec![2, 3, 4])`: on
    // the row's mark of the one column MIR lends beside the
    // temporary, in the same aggregate or call, v2's.)
    if drop_note {
        let beside: BTreeSet<&String> = body.model.drop_records.iter()
            .filter(|d| d.temporary && identity.effects.contains(&d.id))
            .flat_map(|d| d.lent_with.iter()).collect();
        let lent: Vec<usize> = (0..pending_dots.len()).filter(|&i| on_row(&pending_dots[i]) && beside.contains(&pending_dots[i].var)).collect();
        // (sp1 F6: else the one binding on the row a part of the temporary
        // is copied or moved into, by MIR, `parts_into`: `let (b, _) = if c
        // { (1, mk()) } else { (2, mk()) }`'s `_6 = copy (_7.0)` gives b,
        // never another column's stroke across the row, a's.)
        let lent = if lent.is_empty() {
            let into: BTreeSet<rustc_middle::mir::Local> = body.model.drop_records.iter()
                .filter(|d| d.temporary && d.place.projection.is_empty() && identity.effects.contains(&d.id))
                .flat_map(|d| body.parts_into.get(&d.place.local).into_iter().flatten())
                .filter(|(_, r)| *r == row).map(|(l, _)| *l).collect();
            let mut found: Vec<usize> = (0..pending_dots.len()).filter(|&i| on_row(&pending_dots[i]) && !pending_dots[i].dead
                && pending_dots[i].locals.iter().any(|l| into.contains(l))).collect();
            found.dedup_by_key(|i| pending_dots[*i].var.clone());
            found
        } else { lent };
        if let [index] = lent[..] {
            let var = pending_dots[index].var.clone();
            append_drop_note_meta(&mut pending_dots, index, text, identity, clause_key, clause.meta.clone());
            break 'place Some(at_home("dot", &var));
        }
    }
    if drop_note {
        let cs: &[Clause] = if clause.meta.qualifiers.is_empty() { &clause.meta.clauses } else { &[] };
        if let Some((hash, column)) = any_stroke(&pending_strokes) { add_stroke_note(&mut pending_strokes, hash, display_row, line, &rendered, cs, &home_tokens, rctx.contract.enabled(), &paths); break 'place Some(at_home("line", &column)); }
    }
    // (D27: a temporary's mark states the temporary's own
    // facts; another place's statement goes on a named
    // variable's mark of the row first.)
    if let Some(index) = pending_dots.iter().enumerate().filter(|(_, d)| on_row(d)).min_by_key(|(_, d)| (crate::svg_generator::hover_messages::is_temporary_name(&d.var), d.x)).map(|(i, _)| i) {
        let var = pending_dots[index].var.clone();
        append_drop_note_meta(&mut pending_dots, index, text, identity, clause_key, clause.meta.clone());
        break 'place Some(at_home("dot", &var));
    }
    // (A stroke of any column across the row.)
    if let Some((hash, column)) = any_stroke(&pending_strokes).filter(|_| own_logo.is_none()) {
        let cs: &[Clause] = if clause.meta.qualifiers.is_empty() { &clause.meta.clauses } else { &[] };
        add_stroke_note(&mut pending_strokes, hash, display_row, line, &rendered, cs, &home_tokens, rctx.contract.enabled(), &paths);
        break 'place Some(at_home("line", &column));
    }
    if let Some(found) = logo_home() {
        break 'place Some(home_on_logo(logo_notes, found, false));
    }
    no_home = true;
    about = candidates;
    break 'place None;
    };
    rs.bottom = bottom;
    ClauseHomeResult { homed, no_home, about }
}

/// Stage 4: homes statements that found no home on their own row onto nearby dots,
/// caller call-marks ("Inside `f`: ..."), or records them as omitted/unplaced.
fn home_unplaced_statements(
    rs: &mut RenderState<'_>,
    arrows: &ModelArrows,
    logo_notes: &mut BTreeMap<usize, Vec<crate::svg_generator::svg_frontend::statement::LogoNote>>,
    unplaced: Vec<Unplaced<'_>>,
) {
    let bodies = rs.bodies;
    let vd = rs.vd;
    let layout = rs.layout;
    let svg_rows = rs.svg_rows;
    let y_of = |line: usize| rs.display.get(&ModelRow(line)).map(|&SvgRow(row)| (row, get_y_axis_pos(row)));
    let rctx = &mut *rs.rctx;
    let mut pending_dots = &mut rs.pending_dots;
    for u in unplaced {
        let ix = u.body.function.body.index;
        let line_of_row = |display_row: usize| svg_rows.panel_line(SvgRow(display_row)).0;
        let class = no_home_class(u.body, &u.stated, u.transfer);
        let name = u.body.label.trim_matches('`').to_owned();
        // (The function's calls in this crate, by MIR location, and each
        // call's mark in its caller: the call's ƒ, the logo of an arrow it
        // gives or takes, nearest its row; else the caller's dot standing
        // for the call's effect, the column its result goes into.)
        enum CallMark { Logo(usize), Dot(usize) }
        let mut calls: Vec<(CallMark, contract::Home)> = Vec::new();
        for caller in bodies {
            let cx = caller.function.body.index;
            for (call, call_row, _) in caller.local_calls.iter().filter(|(_, _, callee)| *callee == u.body.function.body) {
                let logo = arrows.logos.iter().filter(|(b, _, _, at)| *b == cx && at.records.contains(call)).min_by_key(|(_, r, _, _)| (r.abs_diff(*call_row), *r));
                if let Some(&(_, r, id, _)) = logo {
                    calls.push((CallMark::Logo(id), contract::Home { elem: "fn", var: String::new(), line: y_of(r).map_or(r, |(d, _)| line_of_row(d)), at: None, inside: None }));
                } else if let Some(i) = pending_dots.iter().position(|d| d.body == cx && !d.dead && d.at.iter().any(|at| at == call)) {
                    calls.push((CallMark::Dot(i), contract::Home { elem: "dot", var: crate::expr_visitor_utils::display_text(&pending_dots[i].var), line: line_of_row(pending_dots[i].row), at: None, inside: None }));
                }
            }
        }
        let called = bodies.iter().any(|b| b.local_calls.iter().any(|(_, _, callee)| *callee == u.body.function.body));
        if class.implied() {
            match calls.first() {
                Some((_, by)) => declare_implied(&mut rctx.unplaced, rctx.contract.enabled(), &u, class.code(), by),
                None if called => declare(&mut rctx.unplaced, rctx.contract.enabled(), &u,
                    "the caller's mark for the call would imply it (D58.4), but no call of its function has a mark in its caller: no ƒ and no dot of the call (D46.4's correction: no new ƒ)"),
                None => declare(&mut rctx.unplaced, rctx.contract.enabled(), &u,
                    "the caller's mark for the call would imply it (D58.4), but no function in this crate calls it (`main`, a function only called through a pointer or by the standard library, or one never called)"),
            }
            continue;
        }
        if class == NoHomeClass::Other {
            let why = if u.stated.kind == "note:result" {
                "a call's result passed straight into another call on a row where its function draws no mark and neither call has a ƒ (D46.4's correction: no new ƒ); D58.4 homes no such statement"
            } else {
                "D58.4 homes no statement of this class (only an owned argument of a `_` parameter, code that never runs, a reference to a static returned, an element of a returned `vec!`, a temporary's drop, and a call result passed to another call)"
            };
            declare(&mut rctx.unplaced, rctx.contract.enabled(), &u, why);
            continue;
        }
        // (A temporary's drop: on its operands' columns, its path named.)
        let mut text = u.text.clone();
        let mut operands: Option<BTreeSet<rustc_middle::mir::Local>> = None;
        if class == NoHomeClass::TempDrop {
            let records: Vec<&crate::facts::draw_model::DropRecord> = u.stated.drops.iter()
                .filter_map(|id| u.body.model.drop_records.iter().find(|d| d.id == *id)).collect();
            let locals: BTreeSet<rustc_middle::mir::Local> = records.iter()
                .flat_map(|d| u.body.temp_operands.get(&d.place.local).into_iter().flatten().copied()).collect();
            if locals.is_empty() {
                declare(&mut rctx.unplaced, rctx.contract.enabled(), &u, "a temporary's drop, none of whose operands is a variable RustViz draws (a call's result, a constant)");
                continue;
            }
            if let Some(rest) = u.on_this_path_body.as_deref() {
                let words: BTreeSet<Option<String>> = records.iter().map(|d| u.body.temp_drop_paths.get(&d.id.occurrence.at).cloned().flatten()).collect();
                let words: Vec<Option<String>> = words.into_iter().collect();
                let [Some(words)] = words.as_slice() else {
                    declare(&mut rctx.unplaced, rctx.contract.enabled(), &u, "a temporary's drop on paths no branch the student wrote names: \"On this path\" would read as another mark's path (G3)");
                    continue;
                };
                text = if words.is_empty() { upper_first(rest) } else { format!("{words}, {rest}") };
            }
            operands = Some(locals);
        }
        // (Another row's "here" is not this one's: "is dropped here" reads
        // "is dropped" after "At L<n>:".)
        let plain = text.trim_end_matches('.');
        let plain = plain.strip_suffix(" here").unwrap_or(plain);
        let at_line = format!("At L{}:", u.line);
        let at_text = if plain.starts_with(&at_line) { plain.to_owned() } else { format!("{at_line} {}", lower_first(plain)) };
        // (Its function's marks: dots of code that runs and calls' logos,
        // by distance from its row, then its own column's first, then the
        // earlier row, then left to right. A temporary's drop: only its
        // operands' dots.)
        enum Near { Dot(usize), Logo(usize, usize) }
        let mut near: Vec<((usize, bool, usize, u8, i64), Near)> = Vec::new();
        for (i, d) in pending_dots.iter().enumerate().filter(|(_, d)| d.body == ix && !d.dead) {
            if operands.as_ref().is_some_and(|ops| !d.locals.iter().any(|l| ops.contains(l))) { continue; }
            near.push(((d.row.abs_diff(u.display_row), !u.about.contains(&d.var), d.row, 0, d.x), Near::Dot(i)));
        }
        if operands.is_none() {
            for &(_, r, id, _) in arrows.logos.iter().filter(|(b, _, _, _)| *b == ix) {
                let Some((d, _)) = y_of(r) else { continue };
                near.push(((d.abs_diff(u.display_row), true, d, 1, 0), Near::Logo(r, id)));
            }
        }
        near.sort_by_key(|(key, _)| *key);
        let at_meta = if !u.clauses.is_empty() && class != NoHomeClass::TempDrop {
            let mut cs = u.clauses.clone();
            let c0 = cs[0].text.trim_end_matches('.');
            let c0 = c0.strip_suffix(" here").unwrap_or(c0);
            cs[0].text = if c0.starts_with(&at_line) { c0.to_owned() } else { format!("{at_line} {}", lower_first(c0)) };
            LineMeta { clauses: cs, tokens: u.tokens.clone(), ..Default::default() }
        } else { LineMeta { tokens: u.tokens.clone(), ..Default::default() } };
        let homed = match near.first().map(|(_, n)| n) {
            Some(&Near::Dot(i)) => {
                append_drop_note_meta(&mut pending_dots, i, &at_text, &MarkIdentity::default(), None, at_meta.clone());
                Some(contract::Home { elem: "dot", var: crate::expr_visitor_utils::display_text(&pending_dots[i].var), line: line_of_row(pending_dots[i].row), at: Some(u.line), inside: None })
            }
            Some(&Near::Logo(r, id)) => {
                let notes = logo_notes.entry(id).or_default();
                match notes.iter_mut().find(|n| n.text == at_text) {
                    Some(n) => absorb_tokens(&mut n.tokens, &u.tokens),
                    None => notes.push(crate::svg_generator::svg_frontend::statement::LogoNote { tokens: u.tokens.clone(), ..crate::svg_generator::svg_frontend::statement::LogoNote::off_row(at_text.clone()) }),
                }
                Some(contract::Home { elem: "fn", var: String::new(), line: y_of(r).map_or(r, |(d, _)| line_of_row(d)), at: Some(u.line), inside: None })
            }
            None => None,
        };
        if homed.is_some() {
            continue;
        }
        if operands.is_some() {
            declare(&mut rctx.unplaced, rctx.contract.enabled(), &u, "a temporary's drop, and no column of its operands has a mark in code that runs");
            continue;
        }
        // (A function that draws nothing, no mark of code that runs: each
        // of its calls' marks in its callers.)
        let inside_text = format!("Inside {}: {}", with_code_spans(&u.body.label), lower_first(plain));
        let mut homes: Vec<contract::Home> = Vec::new();
        for (mark, home) in &calls {
            match *mark {
                CallMark::Logo(id) => {
                    let notes = logo_notes.entry(id).or_default();
                    match notes.iter_mut().find(|n| n.text == inside_text) {
                        Some(n) => absorb_tokens(&mut n.tokens, &u.tokens),
                        None => notes.push(crate::svg_generator::svg_frontend::statement::LogoNote { tokens: u.tokens.clone(), ..crate::svg_generator::svg_frontend::statement::LogoNote::off_row(inside_text.clone()) }),
                    }
                }
                CallMark::Dot(i) => append_drop_note_meta(&mut pending_dots, i, &inside_text, &MarkIdentity::default(), None, LineMeta { tokens: u.tokens.clone(), ..Default::default() }),
            }
            homes.push(contract::Home { at: Some(u.line), inside: Some(name.clone()), ..home.clone() });
        }
        if !homes.is_empty() {
            continue;
        }
        // (lfM, D62: code that never runs in a function that draws nothing
        // but columns of that code, `if true { return; } let p2 = …;`: the
        // note goes on those columns' header labels, an element rv3 draws,
        // since no mark of the function is drawn. The outermost of each
        // struct's columns only.)
        if class == NoHomeClass::Never {
            let mut dead_only: Vec<(String, u64)> = vd.timelines.iter()
                .filter(|(h, t)| !t.resource_access_point.is_fn() && layout.contains_key(h)
                    && vd.fn_source_lines.get(h).is_some_and(|s| s.body.index == ix)
                    && !pending_dots.iter().any(|d| d.hash == **h))
                .map(|(&h, t)| (t.resource_access_point.name().clone(), h)).collect();
            dead_only.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
            let outer: Vec<&(String, u64)> = dead_only.iter().filter(|(name, _)| !dead_only.iter()
                .any(|(other, _)| name.strip_prefix(other.as_str()).is_some_and(|rest| rest.starts_with('.')))).collect();
            if let Some((first, _)) = outer.first() {
                let note = at_text.clone();
                for (_, hash) in &outer {
                    let entry = rctx.header_notes.entry(*hash).or_default();
                    let raw = if at_meta.clauses.len() == 2 && entry.iter().any(|(e, _)| e.contains(at_meta.clauses[1].text.trim_end_matches('.'))) {
                        at_meta.clauses[0].text.as_str()
                    } else {
                        note.as_str()
                    };
                    let text = format!("{}.", raw.trim_end_matches('.'));
                    // (S5: the note keeps what it states, for the header's `data-rv-stmt`.)
                    match entry.iter_mut().find(|(e, _)| *e == text) {
                        Some((_, t)) => absorb_tokens(t, &u.tokens),
                        None => entry.push((text, u.tokens.clone())),
                    }
                }
                let _ = first;
                continue;
            }
        }
        // (fubatch2 item 3, D46.1: a macro's result passed straight into a
        // call of a function of this crate, in a function that draws
        // nothing, `consume_once(vec![1])` in a `main` with no variables:
        // where the value goes, the callee's parameter, whose first mark
        // is its arrival from the caller. Said as D58.4 says a statement
        // of another function, "Inside `main`: …", never "At L<n>:" on a
        // mark of another row. A call's result, `show(id(3))`, stays
        // no_home (D46.4, `d46_statements_have_a_home_in_their_function_on_their_row`).)
        if class == NoHomeClass::PassedResult {
            let param_dot = u.stated.results.iter().find_map(|arrow| {
                let r = u.body.model.arrow_records.iter().find(|r| r.arrow == *arrow)?;
                r.from_call.as_deref().filter(|c| c.trim_end_matches("()").ends_with('!'))?;
                let consumer = r.consumer?;
                let result = r.call_result.as_ref().filter(|o| o.place.projection.is_empty())?.place.local;
                let (_, _, callee) = u.body.local_calls.iter().find(|(at, _, _)| *at == consumer)?;
                let position = u.body.local_call_args.get(&consumer)?.iter().position(|l| *l == Some(result))?;
                let param = rustc_middle::mir::Local::from_usize(position + 1);
                let callee = bodies.iter().find(|b| b.function.body == *callee)?.function.body.index;
                pending_dots.iter().enumerate().filter(|(_, d)| d.body == callee && !d.dead && d.locals.contains(&param))
                    .min_by_key(|(_, d)| (d.row, d.x)).map(|(i, _)| i)
            });
            if let Some(i) = param_dot {
                append_drop_note_meta(&mut pending_dots, i, &inside_text, &MarkIdentity::default(), None, LineMeta { tokens: u.tokens.clone(), ..Default::default() });
                continue;
            }
        }
        let why = if called {
            "its function draws nothing, and its calls have no mark in their callers: no ƒ and no dot of the call (D46.4's correction: no new ƒ)"
        } else {
            "its function draws nothing, and no function in this crate calls it (`main`, a function only called through a pointer or by the standard library, or one never called)"
        };
        declare(&mut rctx.unplaced, rctx.contract.enabled(), &u, why);
    }
}

/// Stage 5: attaches manual drops, never-return drops, and
/// restricted-place/reborrow-kill notes onto existing column dots and strokes.
fn attach_body_supplemental_notes(rs: &mut RenderState<'_>) {
    let bodies = rs.bodies;
    let vd = rs.vd;
    let svg_rows = rs.svg_rows;
    let display = &rs.display;
    let source_to_panel = &rs.source_to_panel;
    let mut pending_dots = &mut rs.pending_dots;
    let pending_strokes = &mut rs.pending_strokes;
    let col_lanes = &rs.col_lanes;
    let bottom = rs.bottom;
    // agg3 (MD-DROP): on the wrapper's own mark on the call's row, else
    // the row's or the nearest one (D46, D58.4).
    for body in bodies {
        let ix = body.function.body.index;
        let line_of_row = |display_row: usize| svg_rows.panel_line(SvgRow(display_row)).0;
        for (line, label, text) in &body.manual_drops {
            let line = source_to_panel.get(line).copied().unwrap_or(*line);
            let near = pending_dots.iter().enumerate().filter(|(_, d)| d.body == ix && !d.dead)
                .map(|(i, d)| ((line_of_row(d.row).abs_diff(line), d.var != *label, line_of_row(d.row), d.x), i)).min_by_key(|(key, _)| *key);
            let Some(((distance, ..), i)) = near else { continue };
            let text = if distance == 0 { text.clone() } else { format!("At L{line}: {text}") };
            append_drop_note(&mut pending_dots, i, &text, &MarkIdentity::default(), None);
        }
    }
    // agg4 (NEVER-FN): what a call that loops forever or ends the process
    // means for a place in scope that has no mark of its own saying it
    // (its line goes on past the call's row): on its own mark on that row,
    // else the row's, else its own nearest, "At L<n>:" (D46, D58.4).
    for body in bodies {
        let ix = body.function.body.index;
        let line_of_row = |display_row: usize| svg_rows.panel_line(SvgRow(display_row)).0;
        for (line, label, text) in &body.never_drops {
            // (intR16: also where a never-returning path's own end says it,
            // under rgap2's "On the path that calls …:" prefix or for
            // "whatever s still holds": the same call's statement for the
            // same place, once.)
            let lead = text.split_once(", so the code after it never runs").map_or(text.as_str(), |(lead, _)| lead);
            let named = styled_name_html(label);
            let line = source_to_panel.get(line).copied().unwrap_or(*line);
            if pending_dots.iter().any(|d| d.body == ix && d.lines.iter().any(|l| l.contains(text.as_str())
                || (line_of_row(d.row) == line && l.contains(lead) && l.contains(named.as_str())))) { continue; }
            let near = pending_dots.iter().enumerate().filter(|(_, d)| d.body == ix && !d.dead)
                .map(|(i, d)| {
                    let distance = line_of_row(d.row).abs_diff(line);
                    ((distance > 0, distance > 0 && d.var != *label, distance, d.var != *label, line_of_row(d.row), d.x), i)
                }).min_by_key(|(key, _)| *key);
            let Some(((off_row, ..), i)) = near else { continue };
            let text = if off_row { format!("At L{line}: {}", lower_first(text)) } else { text.clone() };
            append_drop_note(&mut pending_dots, i, &text, &MarkIdentity::default(), None);
        }
    }
    // agg3 (DEAD-JOIN, D46.2/D62): a place moved on every path that runs
    // where borrow checking still counts a path, which never runs, that
    // leaves it holding a value (`Cell::borrowck_maybe`: the block a
    // `break` leaves past an `if true`'s dead fall-through). It draws no
    // line there, so nothing says it: the first row it holds, on the
    // place's own mark there, else the row's (D46), else the nearest one
    // "At L<n>:" (D58.4).
    for body in bodies {
        let ix = body.function.body.index;
        let line_of_row = |display_row: usize| svg_rows.panel_line(SvgRow(display_row)).0;
        for place in body.model.places.values() {
            let mut rows: Vec<usize> = place.observations.values().flatten().map(|o| o.row).collect();
            rows.sort_unstable();
            rows.dedup();
            let checked = |row: usize| body.model.sites.places[place.place_ix.0 as usize].typed.iter().any(|p| vd.state_table.incoming_cell(body.function, p, row).is_some_and(|c| c.borrowck_maybe
                && c.init == crate::facts::table::Init::Moved && c.local.is_some_and(|l| place.locals.contains(&l))));
            let Some(&first) = rows.iter().find(|&&row| checked(row)) else { continue };
            // (On the place's own first mark from there on, while the state
            // holds: another column's mark would only crowd it.)
            let line = source_to_panel.get(&first).copied().unwrap_or(first);
            let own = |d: &SingleDot| d.var == place.name && d.locals.iter().any(|l| place.locals.contains(l));
            let Some((i, d)) = pending_dots.iter().enumerate().filter(|(_, d)| d.body == ix && !d.dead && own(d) && line_of_row(d.row) >= line)
                .min_by_key(|(_, d)| (line_of_row(d.row), d.x)) else { continue };
            let mark_row = rows.iter().copied().filter(|&r| source_to_panel.get(&r).copied().unwrap_or(r) <= line_of_row(d.row)).max().unwrap_or(first);
            // (Not a mark that gives it a value again: what it says is the
            // new value.)
            if !checked(mark_row) || d.events.contains(&"acquire") { continue; }
            // A merged entry has its own evidence from all incoming edges.
            // The row's incoming cell can describe just one of those paths.
            if place.boundaries.iter().any(|b| b.entry && b.merge && b.sites.iter().any(|s| d.identity.sites.contains(s))
                && entry_keeps_value(body, &vd.state_table, place, b)) { continue; }
            let me = styled_name_html(&place.name);
            let text = format!("{me} was moved out, so it can't be used here");
            append_drop_note(&mut pending_dots, i, &text, &MarkIdentity::default(), None);
        }
    }
    // lfM (R3, D54.1 extended to `continue`): a loop body's closing brace
    // that states a `continue`'s scope end there puts it on the `continue`'s
    // own row, where rustc drops the local on that exit, as a `break`'s is
    // (D54.1); and a `break`'s scope end already stated on its own row isn't
    // restated at the brace ("here" would be false). S4: driven by structured
    // `LineMeta` from `exit_condition`/`scope::exit_text`, with zero English
    // parsing or string scanning for exit clauses or drop flags.
    {
        // (The exit conditions name panel lines: back to display rows.)
        let panel_rows: BTreeMap<usize, usize> = source_to_panel.iter().filter_map(|(src, panel)| Some((*panel, display.get(&ModelRow(*src))?.0))).collect();
        let mut added: Vec<SingleDot> = Vec::new();
        let mut to_append: Vec<(usize, String, LineMeta)> = Vec::new();
        for i in 0..pending_dots.len() {
            let d = &pending_dots[i];
            if d.dead || !d.events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_drop" | "exit_path_scope_end")) { continue; }
            let mut keep: Vec<(String, Option<LineKey>, LineMeta)> = Vec::new();
            let mut moved: Vec<(usize, String, LineMeta)> = Vec::new();
            let mut restated_breaks: BTreeSet<usize> = BTreeSet::new();
            for (j, line) in d.lines.iter().enumerate() {
                let key = d.keys.get(j).copied().flatten();
                let meta = d.metas.get(j).cloned().unwrap_or_default();
                let source_row = |r: usize| panel_rows.get(&r).copied();
                if let Some((LoopExitKind::Continue, r)) = meta.loop_exit.filter(|_| meta.scope_here) {
                    if source_row(r).is_some_and(|dr| dr != d.row) {
                        let text = if meta.normal_scope_wrapped {
                            meta.exit_core.clone().unwrap_or_else(|| line.clone())
                        } else {
                            line.clone()
                        };
                        let mut moved_meta = meta;
                        moved_meta.normal_scope_wrapped = false;
                        moved.push((r, text, moved_meta));
                        continue;
                    }
                }
                if let Some((LoopExitKind::Break, r)) = meta.loop_exit {
                    let core = meta.exit_core.as_deref().map(|s| s.trim_end_matches('.'));
                    let stated = core.is_some() && source_row(r).filter(|dr| *dr != d.row).is_some_and(|dr| pending_dots.iter().any(|o| o.body == d.body && o.hash == d.hash
                        && o.row == dr && o.metas.iter().any(|om| om.loop_exit == Some((LoopExitKind::Break, r))
                            && om.exit_core.as_deref().map(|s| s.trim_end_matches('.')) == core)));
                    if stated { restated_breaks.insert(r); continue; }
                }
                keep.push((line.clone(), key, meta));
            }
            if moved.is_empty() && keep.len() == d.lines.len() { continue; }
            let was_dropped = d.drop || d.metas.iter().any(|m| m.states_drop);
            let mut placed: BTreeSet<usize> = BTreeSet::new();
            for (r, text, meta) in moved {
                let Some(&dr) = panel_rows.get(&r) else { keep.push((text, None, meta)); continue };
                // (The column's own dot on that row and lane, or on that row
                // where no stroke crosses it (the fork of a one-line `let …
                // else { continue; }`), says it: one mark per spot.)
                let stroke = stroke_across(&pending_strokes, d.hash, dr, &StrokePaths::default());
                let lane_x = stroke.and_then(|(_, _, x)| col_lanes.get(&d.hash).and_then(|lanes| lanes.iter().copied()
                    .min_by(|a, b| (*a as f64 - x).abs().total_cmp(&(*b as f64 - x).abs()))));
                let existing = pending_dots.iter().position(|o| o.body == d.body && o.hash == d.hash && o.row == dr && !o.dead
                    && (stroke.is_none() || lane_x == Some(o.x)));
                if let Some(j) = existing {
                    to_append.push((j, text, meta));
                    placed.insert(r);
                    continue;
                }
                let (Some((owner_key, is_member, _)), Some(lane_x)) = (stroke, lane_x) else { keep.push((text, None, meta)); continue };
                placed.insert(r);
                if let Some(existing) = added.iter_mut().find(|o| o.hash == d.hash && o.row == dr) {
                    if !existing.lines.contains(&text) { existing.lines.push(text); existing.keys.push(None); existing.metas.push(meta); }
                    continue;
                }
                let mut dot = d.clone();
                dot.row = dr;
                dot.x = lane_x;
                dot.y = get_y_axis_pos(dr);
                dot.owner_key = owner_key;
                dot.is_member = is_member;
                dot.events = vec!["exit_path_drop"];
                // (No handle: S5d's records are the boundaries' dots'.)
                dot.contract_mark = None;
                dot.drop = meta.definite_drop_here;
                dot.lines = vec![text];
                dot.keys = vec![None];
                dot.metas = vec![meta];
                dot.notes = Vec::new();
                dot.at = BTreeSet::new();
                dot.stated_ends = Vec::new();
                dot.exit_conditions = BTreeMap::new();
                dot.drops = Vec::new();
                added.push(dot);
            }
            let d = &mut pending_dots[i];
            // (A brace no path reaches keeps its mark, the column's end, and
            // says so: its scope ends are the exits'.)
            if keep.is_empty() {
                let n = styled_name_html(&d.var);
                let dropped = if was_dropped { " and its resource is dropped" } else { "" };
                keep.push((format!("No path reaches this closing brace: every pass leaves the loop body through the exits above, where {n} goes out of scope{dropped} if it was in scope"), None, LineMeta::default()));
            }
            d.lines = keep.iter().map(|(l, _, _)| l.clone()).collect();
            d.keys = keep.iter().map(|(_, k, _)| *k).collect();
            d.metas = keep.into_iter().map(|(_, _, m)| m).collect();
        }
        for (j, text, meta) in to_append {
            append_drop_note_meta(&mut pending_dots, j, &text, &MarkIdentity::default(), None, meta);
            let d = &mut pending_dots[j];
            if !d.events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_drop")) { d.events.push("exit_path_drop"); }
        }
        pending_dots.extend(added);
    }
    rs.bottom = bottom;
}

/// Stage 6: merges co-located terminal dots, applies approximation notes and
/// per-column sentence tagging, paints all `pending_dots` into `output`, runs
/// contract censuses, and renders all `GivenArrow`s.
fn finalize_dots_and_render_arrows(
    rs: RenderState<'_>,
    mut arrows: ModelArrows,
    logo_notes: BTreeMap<usize, Vec<crate::svg_generator::svg_frontend::statement::LogoNote>>,
) -> (i64, i32) {
    let RenderState {
        bodies, output, vd, layout, registry, width, plan_only: _,
        svg_rows, source_to_panel, rctx, bottom, mut painted,
        col_lanes: _, arrow_lanes, mut pending_dots, mut pending_strokes, mut strokes, own_marks, ..
    } = rs;
    // A statement about the binding receiving a static reference
    // belongs on its dot. Other static operations have no local home.
    let mut marks = BTreeMap::<_, Vec<&str>>::new();
    let mut note_bodies = BTreeMap::<_, BTreeSet<_>>::new();
    for body in bodies {
        for s in &body.static_statements {
            let Some(&SvgRow(row)) = rs.display.get(&ModelRow(s.row)) else { continue };
            if let Some(i) = s.holder.and_then(|l| pending_dots.iter().position(|d|
                d.body == body.function.body.index && !d.dead && d.row == row && d.locals.contains(&l))) {
                append_drop_note(&mut pending_dots, i, &s.text, &MarkIdentity::default(), None);
            } else {
                let item = (s.item.krate.as_u32(), s.item.index.as_u32());
                marks.entry((item, &s.name, row)).or_default().push(&s.text);
                if crate::text_oracle::v2::enabled() && s.item.is_local() {
                    note_bodies.entry((item, row)).or_default().insert(body.function.body.index.as_u32());
                }
            }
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
        let (mut lines, mut events): (Vec<String>, Vec<&'static str>) = (Vec::new(), Vec::new());
        for &i in &group {
            for line in &pending_dots[i].lines { if !lines.contains(line) { lines.push(line.clone()); } }
            for event in &pending_dots[i].events { if !events.contains(event) { events.push(event); } }
        }
        for &i in &group { pending_dots[i].lines = lines.clone(); pending_dots[i].events = events.clone(); }
    }
    // Attach `ApproxNote`s (source-row notes)
    // via `titles::apply_approx_notes`, then emit SVGs.
    titles::apply_approx_notes(&mut pending_dots, &vd.approx_notes, svg_rows);
    // An operation's note goes on its column's dot that states an effect
    // at the operation's MIR location.
    for note in &vd.approx_notes {
        let ApproxNote::Operation { hash, at: Some(at), text } = note else { continue };
        for dot in pending_dots.iter_mut().filter(|d| d.hash == *hash && d.at.contains(at)) {
            dot.push_note_once(titles::DotNote::Other(text.clone()));
        }
    }
    for body in bodies {
        body_notes(body, &mut pending_dots, &source_to_panel, svg_rows);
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
    decision_paths::connect(&mut pending_dots, &mut pending_strokes, &mut strokes, width, bodies, &rs.display, &mut arrows);
    let plain_ends = fork_paths::terminals(&pending_dots, &mut pending_strokes, &mut strokes, width, bodies);
    fork_paths::separate(&mut pending_dots, &mut pending_strokes, &mut strokes, width, &mut arrows, bodies);
    fork_paths::junctions(&mut pending_dots, &mut pending_strokes, &mut strokes, width, bodies, &arrows, vd);
    skipped_moves::separate(&pending_dots, &mut pending_strokes, &mut strokes, bodies);
    skipped_moves::forks(&pending_dots, &mut pending_strokes, &mut strokes, bodies);
    skipped_moves::arms(&pending_dots, &mut pending_strokes, &mut strokes, bodies);
    skipped_moves::corners(&pending_dots, &mut pending_strokes, &mut strokes);
    // tr2, S5: each sentence a dot states, tagged with the effects it
    // states: a line keyed to an effect's MIR occurrence (`LineKey`) with
    // that dot's effects there, any other with the dot's effects. The tags
    // go through serialization with their lines (`StmtTokens`) to the
    // dot's `data-rv-stmt`, where the contract check reads them.
    let effect_keys: BTreeMap<rustc_hir::def_id::DefIndex, BTreeMap<EffectId, ((usize, usize), bool)>> = if rctx.contract.enabled() {
        bodies.iter().map(|b| (b.function.body.index, b.model.effect_ids.iter().map(|(id, _)| (id.clone(),
            (b.model.exec_key(id.occurrence.at), matches!(id.role, Fx::BorrowEnd | Fx::HoldEnd)))).collect())).collect()
    } else { BTreeMap::new() };
    // (A dot split in two has a second disk, which arrows also hop.)
    let ports: Vec<_> = pending_dots.iter().filter(|d| !d.dead).filter_map(|d| d.exit_junction.filter(|&j| j == (d.x, d.y + 12))).collect();
    for dot in pending_dots {
        // (D41.1, lfH, Book c13_10: a dot whose every note is about a
        // macro's own panicking leg, narration that is off by default, adds
        // no mark: an unwind note is tooltip text, never a dot of its own.
        // `v1@L4`'s loan end on `assert_eq!`'s failure leg.)
        if !unwind_notes() && !dot.lines.is_empty()
            && !dot.metas.is_empty() && dot.metas.iter().all(|m| m.panic_leg) && dot.notes.is_empty()
        {
            continue;
        }
        let mut dot = dot;
        let mut note_tokens: Vec<String> = Vec::new();
        if let (true, Some(body), Some(keys)) = (rctx.contract.enabled(), bodies.iter().find(|b| b.function.body.index == dot.body), effect_keys.get(&dot.body)) {
            // (A parameter's entry dot: its arrival from the caller, which
            // has no fact effect, `param:<name>`.)
            let arrival = dot.identity.origins.contains(&"argument").then(|| format!("param:{}", crate::expr_visitor_utils::display_text(&dot.var)));
            let tag = |t: String| crate::facts::draw_model::sites::body_stmt(body.function.body.index.as_u32(), &t);
            // (An effect of the dot that no line's own key claims, a drop at
            // a scope end keyed to its storage end, is stated by the dot as a
            // whole: each of its lines may carry it.)
            let claimed: BTreeSet<&EffectId> = (0..dot.lines.len()).filter_map(|i| dot.keys.get(i).copied().flatten())
                .flat_map(|k| { let own = line_effects(&dot.identity.effects, Some(k), keys); if own.len() < dot.identity.effects.len() { own } else { Vec::new() } })
                .collect();
            // (S5d: or that a line's own tokens already carry: the scope note
            // or scope end that states it, `append_drop_note_meta`.)
            let carried: BTreeSet<&String> = dot.metas.iter().flat_map(|m| &m.tokens).collect();
            let unclaimed: Vec<String> = dot.identity.effects.iter().filter(|e| !claimed.contains(e)).map(crate::facts::draw_model::sites::effect_stmt)
                .filter(|t| !carried.contains(t)).collect();
            for i in 0..dot.lines.len() {
                let mut tokens = line_tokens(&dot.identity.effects, dot.keys.get(i).copied().flatten(), keys);
                if let Some(meta) = dot.metas.get(i) {
                    for &ek in &meta.extra_keys {
                        for t in line_tokens(&dot.identity.effects, Some(ek), keys) {
                            if !tokens.contains(&t) { tokens.push(t); }
                        }
                    }
                }
                let mut tokens: Vec<String> = tokens.into_iter().chain(arrival.clone().map(tag)).collect();
                absorb_tokens(&mut tokens, &unclaimed);
                if dot.metas.len() <= i { dot.metas.resize(i + 1, LineMeta::default()); }
                absorb_tokens(&mut dot.metas[i].tokens, &tokens);
            }
            note_tokens = dot.identity.effects.iter().map(crate::facts::draw_model::sites::effect_stmt).collect();
        }
        let (title, stmt_lines) = {
            let mut raw: Vec<(String, Option<LineKey>, LineMeta)> = dot.lines.into_iter().enumerate()
                .map(|(i, l)| (l, dot.keys.get(i).copied().flatten(), dot.metas.get(i).cloned().unwrap_or_default()))
                .collect();
            if !unwind_notes() {
                raw = crate::svg_generator::svg_frontend::statement::filter_panic_legs(raw, !dot.notes.is_empty(), |(_, _, m)| m.panic_leg);
            }
            let (raw_lines, (raw_keys, raw_metas)): (Vec<String>, (Vec<Option<LineKey>>, Vec<LineMeta>)) =
                raw.into_iter().map(|(l, k, m)| (l, (k, m))).unzip();
            let lines = exit_scope_subsumed(ordered_lines(raw_lines, &raw_keys, raw_metas));
            let mut lines = lines;
            if !dot.dead && lines.len() > 1 {
                if let Some(body) = bodies.iter().find(|b| b.function.body.index == dot.body) {
                    concise::fold(body, &dot.var, &dot.at, &dot.locals, dot.events.contains(&"branch_join"), &mut lines);
                }
            }
            merge_single_dot_lines(lines, &dot.notes, &note_tokens, dot.dead)
        };
        if rctx.contract.enabled() || crate::text_oracle::v2::enabled() {
            if let Some(h) = &dot.contract_mark { dot.identity.marks.push(h.token()); }
        }
        let mut attrs = dot.identity.attrs(dot.body.as_u32());
        if crate::text_oracle::v2::enabled() {
            if let Some((x, y)) = dot.exit_junction {
                attrs.push_str(&rv_attrs::identity_attrs(&[("v2-exit-junction", format!("{x}:{y}"))]));
            }
            if dot.exit_spur {
                attrs.push_str(&rv_attrs::identity_attrs(&[("v2-exit-spur", "1".to_owned())]));
            }
            if let Some((x,hollow)) = dot.staged_stem {
                let brush = if hollow { "hollow" } else { "solid" };
                attrs.push_str(&rv_attrs::identity_attrs(&[("v2-stem",format!("{x}:{brush}"))]));
            }
            if dot.locals.len() == 1 {
                let local = dot.locals.first().unwrap().as_u32();
                attrs.push_str(&rv_attrs::identity_attrs(&[("v2-local", local.to_string())]));
                if let [i]=dot.identity.v2_captures.iter().copied().collect::<Vec<_>>().as_slice() {
                    attrs.push_str(&rv_attrs::identity_attrs(&[("v2-capture",format!("{}:{}",dot.body.as_u32(),i))]));
                }
            }
            // The actual leg of this painted dot, independent of a
            // sample site that can be shared by several drawn paths.
            if let Some(contract::MarkHandle::Dot { leg, .. }) = &dot.contract_mark {
                if let Some((branch, arm)) = leg.0.last() {
                    attrs.push_str(&rv_attrs::identity_attrs(&[("v2", format!("{}:{}:{}", dot.body.as_u32(), branch.0, arm))]));
                }
            }
        }
        let rv = Rv::new(rv_attrs::DOT).events(&dot.events).var_for(dot.hash, &dot.var, &rctx.column_ids).row(dot.row).drop(dot.drop)
            .identity(&attrs).stmts(&stmt_lines, rctx.contract.enabled()).attrs();
        // (Written out with the calls' icons, `DotLayer::flush`: a call's
        // `f` on this dot is painted over it, D42.1.)
        ensure_owner_entry(output, dot.owner_key);
        // (Every dot painted is one the arrows keep clear of, an exit's
        // drop dot too: what the arrow invariants read, `arrow_cost`.)
        painted.dots.push((dot.hash, dot.x, dot.y, dot.row));
        painted.glyphs.push(PaintedGlyph { hash: dot.hash, x: dot.x, y: dot.y, owner_key: dot.owner_key,
            is_member: dot.is_member, drop: dot.drop, title, rv });
    }
    flush_pending_strokes(pending_strokes, output, registry, svg_rows, &rctx.column_ids, &painted.dots, &plain_ends);
    if rctx.contract.enabled() { run_censuses(&mut rctx.contract, bodies, vd, &arrows.census); }
    // Arrows: the model's, drawn by the default's arrow pass (lanes, logo lanes, clearance and route
    // repair: `render_arrows_string_external_events_version`), run on the
    // model's arrows as the walk's event kinds, against these dots and
    // strokes.
    painted.positions = painted.dots.iter().map(|&(_, x, y, _)| (x, y)).chain(ports).collect();
    (painted.legs, painted.cols) = strokes.iter().copied().partition(|((x1, _), (x2, _))| (x1 - x2).abs() > 0.5);
    // Place Return OwnMarks ahead of Call OwnMarks on the same row so wide
    // return L-arrows take the inner gutter slot (bend_x = 44) rather than
    // being pushed out beside column 1 dots by call `f` icons on that row.
    let mut own_marks = own_marks;
    if let Some(tokens) = &rctx.source_functions {
        own_marks.retain(|(body, call, _, glyph, id)| {
            use crate::facts::draw_model::{EffectKind, EffectSlot};
            use crate::svg_generator::svg_frontend::statement::OwnMarkKind;
            // A transfer out of the success binding of a question mark
            // does not establish a second function invocation. Protect
            // linked calls and marks with any independent witness.
            let OwnMarkKind::Call { hash, .. } = &glyph.kind else { return true };
            let [effect] = id.effects.as_slice() else { return true };
            let EffectSlot::Place(source) = &effect.slot else { return true };
            if call.is_none()
                || !matches!(effect.role, EffectKind::Move | EffectKind::Copy)
                || !source.projection.is_empty() || !id.loans.is_empty()
                || !id.v2_returns.is_empty() || !id.v2_captures.is_empty() {
                return true;
            }
            !bodies.iter().any(|b| b.function.body.index == *body
                && b.try_payloads.contains_key(&source.local)
                && (!tokens.contains(hash) || call.and_then(|at| b.model.calls.get(&at))
                    .is_some_and(|c| c.protocol == Some("try")))
                && b.model.arrow_records.iter().any(|r| r.effect.as_ref() == Some(effect)
                    && r.source_place.as_ref() == Some(source)))
        });
    }
    own_marks.sort_by_key(|(_, _, row, m, _)| {
        (*row, !matches!(m.kind, crate::svg_generator::svg_frontend::statement::OwnMarkKind::Return))
    });
    // Keep the actual endpoint of the ƒ. The arrow records may
    // describe earlier calls, and a per-column macro icon only
    // stands for its own argument.
    let call_key = |body: u32, at: Location| {
        rv_attrs::identity_attrs(&[("v2-call", format!("{body}:{}:{}", at.block.as_u32(), at.statement_index))])
    };
    let mut identities = arrows.identities;
    let v2 = crate::text_oracle::v2::enabled();
    if v2 {
        for (body, _, id, sites) in &arrows.logos {
            if let Some(at) = sites.endpoint.filter(|_| sites.column.is_none()) {
                identities.entry(*id).or_default().push_str(&call_key(body.as_u32(),at));
            }
        }
    }
    let (painted, width) = render_given_arrows(output, vd, layout, registry, arrows.events, arrows.ends, arrows.titles, arrows.call_titles, arrows.call_claims, arrows.reference_arguments, arrows.call_store_notes, logo_notes, &arrows.instances, arrows.loans, arrows.named_ends, arrows.end_ys, arrows.arm_tracks, identities, arrows.paths, arrow_lanes, painted, width, rctx,
        own_marks.into_iter().map(|(b, at, _, m, id)| {
            let mut identity = id.attrs(b.as_u32());
            if let Some(at) = at.filter(|_| v2) {
                identity.push_str(&call_key(b.as_u32(), at));
            } else if !id.v2_returns.is_empty() {
                let keys = id.v2_returns.iter().map(|i| format!("{}:{i}", b.as_u32())).collect::<Vec<_>>();
                identity.push_str(&rv_attrs::identity_attrs(&[("v2-return", keys.join(" "))]));
            }
            crate::svg_generator::svg_frontend::statement::OwnMark { identity, ..m }
        }).collect());
    // Statics have no local lifetime column. Give each static its
    // own labelled marks at the MIR operations, beyond the painted
    // lanes and call icons. Never attach a write to a nearby local.
    let mut right = width;
    let mut previous = None;
    let mut x = width;
    for ((item, name, row), lines) in marks {
        if previous != Some(item) {
            x = right + 8;
            right = x + 12 * name.chars().count() as i32 + 12;
            previous = Some(item);
        }
        let y = get_y_axis_pos(row) + 5;
        let title = crate::svg_generator::svg_frontend::statement::serialize_plain(&lines.join(". "));
        let mut rv = Rv::new("note").var(name).row(row).attrs();
        // The visible label is not an identity. Preserve the declaring
        // item and each using body through the proof step only.
        if let Some(bodies) = note_bodies.get(&(item,row)) {
            let ids = bodies.iter().map(|b|format!("{b}:{}",item.1)).collect::<Vec<_>>();
            rv.push_str(&rv_attrs::identity_attrs(&[("v2-static",ids.join(" "))]));
        }
        let label = rv_attrs::escape(name);
        ensure_owner_entry(output, -1);
        output.get_mut(&-1).unwrap().0.dots.push_str(&format!(
            r#"<text x="{x}" y="{y}" class="label tooltip-trigger" data-tooltip-text="{title}"{rv} data-underline="none">{label}</text>"#));
    }
    // Additional V2 marks use the same row centres as the column dots.
    if v2 {
        rctx.v2_rows=rs.display.iter().map(|(source,svg)|(source.0,(svg_rows.panel_line(*svg).0,get_y_axis_pos(svg.0)+5))).collect();
    }
    (bottom.max(painted.ceil() as i64), right)
}

fn arm_kind(body: &super::SingleBody, branch: Option<crate::facts::draw_model::BranchId>) -> crate::svg_generator::hover_messages::ArmKind {
    use crate::svg_generator::hover_messages::ArmKind;
    if branch.is_some_and(|id| body.match_branches.contains(&id)) { ArmKind::Match } else { ArmKind::Conditional }
}
