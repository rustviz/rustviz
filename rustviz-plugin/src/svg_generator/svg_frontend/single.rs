//! `RV3_SINGLE=1`: the single-source renderer (#1966, round B2).
//!
//! Draws a timeline panel from the fact layer's `DrawModel` alone (plus
//! the walk's labels and annotations): strokes are the model's intervals,
//! dots its boundaries, arm columns its per-place forks, arrows its
//! arrows, and the text comes from sentence templates over the boundary's
//! effects with the walk's syntax-only ingredients (`annotations.rs`).
//! Nothing here reads walk events, `event_order`'s binding, the
//! `end_placement` producers or the anchor lookups. The default renderer
//! is untouched; this module only runs when the variable is set.
//!
//! Layout reuses the default's rows (the code panel's row map) and column
//! positions (`compute_column_layout`), and the SVG primitives
//! (`append_line`, the dot and arrow markup, `Rv` attributes), so element
//! ids keep the `col@L{row}:{kind}:{detail}` scheme.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::annotations::{Annotation, EffectKind as AnnKind, Ingredient};
use crate::facts::draw_model::{arm_lane, lane_of, Arrival, Arrow, BodyModel, CellRef, EffectKind as Fx, Interval, Lender, ModelBoundary, Permission, PlaceBranch, Selection};
use crate::facts::table::{FunctionStart, ObservedCell, RowPlanColumn, StateTable};
use super::titles::{self, ColumnIndex, SideFacts};

/// One function's model with what the renderer needs beside it: the
/// fork and join rows of each branch (by the leg label's branch key) and
/// the walk's annotations for the body.
pub(crate) struct SingleBody {
    pub fn_line: usize,
    pub function: FunctionStart,
    pub model: BodyModel,
    pub branches: BTreeMap<String, (Option<usize>, Option<usize>)>,
    pub branch_hirs: BTreeMap<String, rustc_hir::HirId>,
    pub annotations: Vec<Annotation>,
    /// Each branch's arm names as the default's arm texts use them
    /// ("If", "Else", a match arm's pattern), by branch key.
    pub arm_labels: BTreeMap<String, Vec<String>>,
    /// The branches that are a `for` loop's desugared `match` on the
    /// iterator's `next()`, by branch key: the drawing shows one pass of
    /// the loop's body (D13: what the student wrote), so no place forks
    /// there. With each the loop's last line (its closing brace), where
    /// the body's path hands over to the loop's exit, and the index of the
    /// arm that runs the body (`Some(x) =>`; the other one `break`s).
    pub loop_heads: BTreeMap<String, (usize, usize)>,
    /// The HIR ids a boundary's effect sits in, from its MIR location
    /// outward to the statement (`annotations::effect_ancestors`), by
    /// (place, row). An adapter: `ModelBoundary` has the location only.
    pub boundary_hirs: BTreeMap<(String, usize), Vec<rustc_hir::HirId>>,
    /// The ways out on each source row (`break`, `continue`, `return`,
    /// `?`), for the path-conditioned dots of D10.
    pub exits: BTreeMap<usize, Vec<Exit>>,
    /// Each loan's kind (mutable?), by loan id, from its `Borrow` fact: a
    /// release's kind is its loan's.
    pub loan_kinds: BTreeMap<usize, bool>,
    /// `(place, row)` pairs where MIR writes through a dereference (`*b = ...`,
    /// `*r = ...`), from `StatementKind::Assign` / `TerminatorKind::Call`.
    pub deref_writes: BTreeSet<(String, usize)>,
}

/// MIR dereference writes (`*p = ...`), by `(binding name, source line)`.
pub(crate) fn deref_writes(
    tcx: rustc_middle::ty::TyCtxt<'_>,
    body: &rustc_middle::mir::Body<'_>,
    facts: &crate::facts::BodyFacts,
) -> BTreeSet<(String, usize)> {
    use rustc_middle::mir::{ProjectionElem, StatementKind, TerminatorKind};
    let mut out = BTreeSet::new();
    let sm = tcx.sess.source_map();
    for data in body.basic_blocks.iter() {
        for stmt in &data.statements {
            if let StatementKind::Assign(assign) = &stmt.kind {
                let place = assign.0;
                if matches!(place.projection.first(), Some(ProjectionElem::Deref)) {
                    if let Some(name) = facts.bindings.locals.get(&place.local) {
                        let line = sm.lookup_char_pos(stmt.source_info.span.source_callsite().lo()).line;
                        out.insert((name.clone(), line));
                    }
                }
            }
        }
        if let TerminatorKind::Call { destination, .. } = &data.terminator().kind {
            if matches!(destination.projection.first(), Some(ProjectionElem::Deref)) {
                if let Some(name) = facts.bindings.locals.get(&destination.local) {
                    let line = sm.lookup_char_pos(data.terminator().source_info.span.source_callsite().lo()).line;
                    out.insert((name.clone(), line));
                }
            }
        }
    }
    out
}

/// Each loan's kind (mutable?) by loan id, from the body's `Borrow` facts.
pub(crate) fn loan_kinds(facts: &crate::facts::BodyFacts) -> BTreeMap<usize, bool> {
    facts.rows.iter().flat_map(|row| &row.facts).filter_map(|ev| match &ev.fact {
        crate::facts::schema::Fact::Borrow { loan, kind, .. } => Some((*loan, *kind == "mut")),
        _ => None,
    }).collect()
}

/// A way out of a scope written on a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Exit { BreakLoop, BreakBlock, Continue, Return, Try }

impl Exit {
    /// The path condition of a D10 dot ("If the loop ends through the
    /// `break` at L12").
    fn condition(self, row: usize) -> String {
        match self {
            Exit::BreakLoop => format!("If the loop ends through the `break` at L{row}"),
            Exit::BreakBlock => format!("If the block ends through the `break` at L{row}"),
            Exit::Continue => format!("If the loop goes on through the `continue` at L{row}"),
            Exit::Return => format!("If the function returns through the `return` at L{row}"),
            Exit::Try => "If the `?` here returns early".to_owned(),
        }
    }
}

/// The exits written in a body (not its closures), by source line.
pub(crate) fn exit_rows(tcx: rustc_middle::ty::TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> BTreeMap<usize, Vec<Exit>> {
    struct V<'tcx> { tcx: rustc_middle::ty::TyCtxt<'tcx>, out: BTreeMap<usize, Vec<Exit>> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            use rustc_hir::ExprKind;
            let exit = match e.kind {
                ExprKind::Break(dest, _) => Some(match dest.target_id.ok().map(|t| self.tcx.hir_node(t)) {
                    Some(rustc_hir::Node::Expr(rustc_hir::Expr { kind: ExprKind::Loop(..), .. })) => Exit::BreakLoop,
                    _ => Exit::BreakBlock,
                }),
                ExprKind::Continue(_) => Some(Exit::Continue),
                // (not the `return` a `?` desugars to: that exit is the `?`'s)
                ExprKind::Ret(_) if e.span.desugaring_kind().is_none() => Some(Exit::Return),
                ExprKind::Match(_, _, rustc_hir::MatchSource::TryDesugar(_)) => Some(Exit::Try),
                _ => None,
            };
            if let Some(exit) = exit {
                let line = self.tcx.sess.source_map().lookup_char_pos(e.span.lo()).line;
                let row = self.out.entry(line).or_default();
                if !row.contains(&exit) { row.push(exit); }
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut v = V { tcx, out: BTreeMap::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    v.out
}

/// The permission a cell shows (`draw_model`'s rule, which is private).
fn permission_of(cell: crate::facts::table::RowCell<'_>) -> Permission {
    use crate::facts::table::Init;
    let (init, partial, lent, reference_live) = match cell {
        Ok(cell) => (cell.init, cell.parts.is_some(), &cell.lent, cell.reference_live()),
        Err(cell) => (cell.init, !cell.absent.is_empty() || !cell.maybe_absent.is_empty(), &cell.lent,
            cell.reference_type.map(|_| cell.live.0 || !cell.holds.is_empty())),
    };
    let init = match init {
        Init::Own => "own", Init::Moved => "moved", Init::Maybe => "maybe", Init::Partly => "partly", Init::Unassigned => "unassigned",
    };
    Permission {
        init, partial,
        shared: lent.iter().any(|l| l.kind != "mut"),
        mutable: lent.iter().any(|l| l.kind == "mut"),
        reference_live,
    }
}

/// The adapter for annotation lookup: every boundary's HIR ancestry.
pub(crate) fn boundary_hirs(
    tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, model: &BodyModel,
) -> BTreeMap<(String, usize), Vec<rustc_hir::HirId>> {
    use rustc_utils::BodyExt;
    let mut out: BTreeMap<(String, usize), Vec<rustc_hir::HirId>> = BTreeMap::new();
    for (name, place) in &model.places {
        for b in &place.boundaries {
            let Some(at) = b.at else { continue };
            let ancestors = crate::annotations::effect_ancestors(tcx, body.location_to_hir_id(at));
            let entry = out.entry((name.clone(), b.row)).or_default();
            for hir in ancestors {
                if !entry.contains(&hir) { entry.push(hir); }
            }
        }
    }
    out
}

/// The arm names of every branch of a body (`hover_messages`'s arm texts
/// take them: "If", "Else", "If let", a match arm's pattern).
pub(crate) fn arm_labels(
    tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts,
) -> BTreeMap<String, Vec<String>> {
    use rustc_hir::{ExprKind, Node};
    let mut out = BTreeMap::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let key = format!("{:?}", branch.local_id);
        if out.contains_key(&key) { continue; }
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let labels = match expr.kind {
            ExprKind::If(cond, _, _) => {
                let first = if matches!(cond.kind, ExprKind::Let(..)) { crate::svg_generator::data::IF_LET_ARM } else { "If" };
                vec![first.to_owned(), "Else".to_owned()]
            }
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => arms.iter()
                .map(|arm| tcx.sess.source_map().span_to_snippet(arm.pat.span).unwrap_or_default()).collect(),
            _ => continue,
        };
        out.insert(key, labels);
    }
    out
}

thread_local! {
    static BODIES: RefCell<Vec<SingleBody>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn enabled() -> bool {
    std::env::var_os("RV3_SINGLE").is_some_and(|v| v == "1")
}

/// Hands the crate's models to the renderer (called once per crate,
/// before rendering).
pub(crate) fn set_bodies(bodies: Vec<SingleBody>) {
    BODIES.with(|cell| *cell.borrow_mut() = bodies);
}

/// A body's model and the renderer's inputs beside it, built once the walk
/// has registered the body's columns (`shared`: the columns that draw
/// several MIR locals, which the model binds exactly).
#[allow(clippy::too_many_arguments)]
pub(crate) fn single_body<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>,
    bwf: &rustc_borrowck::consumers::BodyWithBorrowckFacts<'tcx>, facts: &crate::facts::BodyFacts,
    table: &StateTable, def_id: rustc_span::def_id::LocalDefId, fn_line: usize,
    shared: &[(String, BTreeSet<rustc_middle::mir::Local>)], annotations: Vec<Annotation>,
) -> SingleBody {
    let function = FunctionStart { body: def_id.to_def_id(), line: fn_line };
    let model = BodyModel::build(tcx, body, bwf, facts, table, function, shared);
    let branch_hirs = facts.switches.iter().filter_map(|s| s.branch.map(|b| (format!("{:?}", b.local_id), b))).collect();
    let mut out = SingleBody {
        fn_line,
        function,
        // (The model's branch rows: the fork is the first test's row, the
        // join where the arms meet, never above the arms' rows.)
        branches: model.branch_rows.clone(),
        branch_hirs,
        arm_labels: arm_labels(tcx, facts),
        loop_heads: model.loop_heads.clone(),
        exits: exit_rows(tcx, def_id),
        loan_kinds: loan_kinds(facts),
        deref_writes: deref_writes(tcx, body, facts),
        boundary_hirs: BTreeMap::new(),
        annotations,
        model,
    };
    out.boundary_hirs = boundary_hirs(tcx, body, &out.model);
    out
}

/// The slant into or out of an arm's column: a third of a row.
const SLANT: i64 = LINE_SPACE / 3;

/// The branches dividing a place that leave `lane`, in fork order.
fn dividing<'a>(plan: &'a BTreeMap<String, PlaceBranch>, lane: &str) -> Vec<(&'a String, &'a PlaceBranch)> {
    let mut out: Vec<(&String, &PlaceBranch)> = plan.iter().filter(|(_, b)| b.forks && b.lane.as_deref() == Some(lane)).collect();
    out.sort_by_key(|(key, b)| (b.fork, b.join, (*key).clone()));
    out
}

/// The branch tree of the conditionals dividing a place that leave
/// `lane`, every arm of each (an implicit `else`, an empty arm), for
/// `layout`: one tree reserves the column's width and places its lanes.
fn lane_tree(plan: &BTreeMap<String, PlaceBranch>, lane: &str) -> Vec<layout::BranchTree> {
    dividing(plan, lane).into_iter().map(|(key, b)| layout::BranchTree {
        split: b.fork.unwrap_or(0),
        merge: b.join.or(b.fork).unwrap_or(0),
        arms: b.arms.iter().map(|arm| layout::ArmTree::new(lane_tree(plan, &arm_lane(lane, key, arm.index)))).collect(),
    }).collect()
}

/// Where one place's lanes are drawn (the anchor registry): each lane's
/// x, each dividing branch's fork and join, and each arm's column ends.
/// Dots, strokes, slants, stop bars and arrow ends all read their
/// coordinates from here.
struct LaneAnchors {
    x: BTreeMap<String, f64>,
    /// Per dividing branch: the y of its fork and of its join, on the lane
    /// it leaves. Nested joins on one source row get distinct anchors: a
    /// branch's join (and fork) is kept within the column of the arm it is
    /// nested in, so an inner join sits a slant above the outer one.
    fork: BTreeMap<String, i64>,
    join: BTreeMap<String, i64>,
    /// Per arm lane: where its column starts and ends, at the ends of its
    /// slants from the fork and to the join.
    top: BTreeMap<String, i64>,
    bottom: BTreeMap<String, i64>,
    /// The arm lanes whose path leaves their branch: their column isn't
    /// bounded by the join.
    open: BTreeSet<String>,
}

impl LaneAnchors {
    fn new(plan: &BTreeMap<String, PlaceBranch>, x0: f64, y: &dyn Fn(usize) -> Option<i64>) -> Self {
        let mut out = Self { x: BTreeMap::new(), fork: BTreeMap::new(), join: BTreeMap::new(), top: BTreeMap::new(), bottom: BTreeMap::new(), open: BTreeSet::new() };
        out.x.insert(String::new(), x0);
        let tree = lane_tree(plan, "");
        out.walk(plan, "", &tree, (i64::MIN, i64::MAX), y);
        out
    }

    fn walk(&mut self, plan: &BTreeMap<String, PlaceBranch>, lane: &str, tree: &[layout::BranchTree],
        (top, bottom): (i64, i64), y: &dyn Fn(usize) -> Option<i64>) {
        for ((key, branch), node) in dividing(plan, lane).into_iter().zip(tree) {
            let parent_x = self.x[lane];
            let fork = branch.fork.and_then(y).map(|f| f.clamp(top, bottom));
            // (A branch whose arms all leave has no join.)
            let join = fork.zip(branch.join.and_then(y)).map(|(fork, j)| j.clamp(fork, bottom.max(fork)));
            if let Some(fork) = fork { self.fork.insert(key.clone(), fork); }
            if let Some(join) = join { self.join.insert(key.clone(), join); }
            let xs = layout::arm_xs(node, parent_x as i64);
            for (arm, (x, sub)) in branch.arms.iter().zip(xs.into_iter().zip(&node.arms)) {
                let label = arm_lane(lane, key, arm.index);
                self.x.insert(label.clone(), x as f64);
                let (column_top, column_bottom) = match (fork, join) {
                    (Some(fork), Some(join)) if fork + SLANT <= join - SLANT => (fork + SLANT, join - SLANT),
                    (Some(fork), Some(join)) => ((fork + join) / 2, (fork + join) / 2),
                    (Some(fork), None) => (fork + SLANT, bottom),
                    _ => (top, bottom),
                };
                self.top.insert(label.clone(), column_top);
                self.bottom.insert(label.clone(), column_bottom);
                // (An arm whose path leaves the branch never reaches the
                // join: its column goes on past the join's row.)
                let leaves = arm.leaves_branch() || join.is_none();
                if leaves { self.open.insert(label.clone()); }
                self.walk(plan, &label, &sub.nested, (column_top, if leaves { bottom } else { column_bottom }), y);
            }
        }
    }

    fn x_of(&self, lane: &str) -> f64 {
        self.x.get(lane).copied().unwrap_or_else(|| self.x[""])
    }

    /// A mark's y on `lane` at a row drawn at `row_y`: on an arm's lane,
    /// within its column (a mark on the fork row at the top, on the join
    /// row at the bottom).
    fn on_lane(&self, lane: &str, row_y: i64) -> i64 {
        match (self.top.get(lane), self.bottom.get(lane)) {
            (Some(&top), _) if self.open.contains(lane) => row_y.max(top),
            (Some(&top), Some(&bottom)) => row_y.clamp(top, bottom.max(top)),
            _ => row_y,
        }
    }
}

/// The marks merged into one dot of a column (`render_with`): their
/// event kinds and sentences, whether it is drawn as a drop, and the
/// fork or join anchor it sits at (`(is a join, branch key)`).
#[derive(Default)]
struct DotEntry {
    events: Vec<&'static str>,
    lines: Vec<String>,
    drop: bool,
    mark: Option<(bool, String)>,
}

fn has_value(p: &Permission) -> bool {
    matches!(p.init, "own" | "maybe" | "partly") && p.reference_live != Some(false)
}

/// Appends an arm's stroke so that every drawn `<line>` carries its own
/// attributes: a solid stroke is one `line` part; a hollow stroke's two
/// sides are `side1` / `side2` parts and a lent stroke's line a `line`
/// part, inside the group that keeps the hover (the checks and the
/// oracle read strokes by their parts). Flagged renderer only.
#[allow(clippy::too_many_arguments)]
fn append_arm_line(
    state: &State, line: &mut VerticalLineData, rap: &ResourceAccessPoint, data: &TimelineColumnData,
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, registry: &Handlebars,
    leg: &str, rv: &dyn Fn(Option<&'static str>) -> String,
) {
    let one_line = match rap {
        ResourceAccessPoint::Owner(_) | ResourceAccessPoint::Struct(_) => matches!(determine_owner_line_styles(rap, state), OwnerLine::Solid),
        _ => matches!((state, rap.is_mut()), (State::FullPrivilege { .. } | State::ResourceMoved { .. }, true)),
    };
    if one_line {
        line.rv = format!(" data-rv-leg=\"{leg}\"{}", rv(Some("line")));
        append_line(state, line, rap, data, output, registry);
        return;
    }
    let group_rv = format!(" data-rv-leg=\"{leg}\"{}", rv(None));
    line.rv = group_rv.clone();
    let before: BTreeMap<i64, (usize, usize)> = output.iter().map(|(k, (a, b))| (*k, (a.timelines.len(), b.timelines.len()))).collect();
    append_line(state, line, rap, data, output, registry);
    let patch = |s: &mut String, from: usize| {
        let chunk = s[from..].to_owned();
        if !chunk.trim_start().starts_with("<g") || !chunk.contains(&group_rv) { return; }
        // (The group keeps its own part-less id, as the default's hover
        // polygon does: the checks skip it.)
        let mut chunk = chunk;
        let parts: &[&'static str] = if chunk.contains("class=\"lent\"") { &["line"] } else { &["side1", "side2"] };
        for part in parts {
            chunk = chunk.replacen("<line data-hash", &format!("<line data-rv-leg=\"{leg}\"{} data-hash", rv(Some(part))), 1);
        }
        s.truncate(from);
        s.push_str(&chunk);
    };
    for (k, (a, b)) in output.iter_mut() {
        let (la, lb) = before.get(k).copied().unwrap_or((0, 0));
        if a.timelines.len() > la { patch(&mut a.timelines, la); }
        if b.timelines.len() > lb { patch(&mut b.timelines, lb); }
    }
}

/// The kind of each loan released at `row` on `name`'s side (lender or
/// holder), from the borrow that made it: the latest `Borrow` between the
/// same two places at or before the release (a release's kind is its
/// loan's, never the lender's state's).
fn released_loan_kinds(arrows: &[Arrow], loans: &BTreeMap<usize, bool>, row: usize, name: &str, lender: bool) -> BTreeSet<bool> {
    arrows.iter().filter_map(|a| match a {
        Arrow::Release { holder, lender: release_lender, loan, row: r }
            if *r == row && if lender {
                matches!(release_lender, Some(Lender::Column(l) | Lender::Deref(l)) if l == name)
            } else { holder.as_deref() == Some(name) } => loans.get(loan).copied(),
        _ => None,
    }).collect()
}

/// Annotations on `body` for `(place, row, kind)` (nearest HIR ancestor first, else row).
fn body_annotations<'a>(body: &'a SingleBody, place: &str, row: usize, kind: AnnKind) -> Vec<&'a Annotation> {
    let mine = |a: &&Annotation| a.key.place == place && a.key.kind.same_effect(kind);
    if let Some(hirs) = body.boundary_hirs.get(&(place.to_owned(), row)) {
        for hir in hirs {
            let found: Vec<_> = body.annotations.iter().filter(mine).filter(|a| a.key.hir == *hir).collect();
            if !found.is_empty() { return found; }
        }
    }
    body.annotations.iter().filter(mine).filter(|a| a.line == row).collect()
}

/// Checks whether an annotation targets `callee` (when the annotation names one).
fn ann_matches_callee(ann: &Annotation, callee_name: Option<&str>) -> bool {
    let Some(target) = callee_name else { return true };
    let mut has_callee = false;
    for ing in &ann.ingredients {
        match ing {
            Ingredient::Callee(c) | Ingredient::Macro(c) => {
                has_callee = true;
                if c == target || c.rsplit("::").next() == target.rsplit("::").next() {
                    return true;
                }
            }
            _ => {}
        }
    }
    !has_callee
}

/// Looks up the latest `Cell` of `place` before `row` (for release certainty checks).
fn place_cell_before<'a>(
    body: &SingleBody,
    table: &'a StateTable,
    name: &str,
    row: usize,
) -> Option<&'a crate::facts::table::Cell> {
    let place = body.model.places.get(name)?;
    let locals = (!place.locals.is_empty()).then_some(&place.locals);
    let col = RowPlanColumn {
        name,
        local: place.locals.iter().copied().next().filter(|_| place.locals.len() == 1),
        locals,
        synthetic: None,
    };
    if let Some((_, &pt)) = place.cell_before.iter().find(|((_, r), _)| *r == row) {
        if let Some(obs) = table.row_plan_cell(body.function, col, pt) {
            if let Ok(cell) = obs.cell { return Some(cell); }
        }
    }
    place.cell_after.iter()
        .filter(|((_, r), _)| *r < row)
        .max_by_key(|((_, r), _)| *r)
        .and_then(|(_, &cref)| resolve_cell(table, body.function, col, cref))
        .and_then(|obs| obs.cell.ok())
}

struct ModelArrows {
    events: Vec<(usize, ExternalEvent)>,
    ends: BTreeMap<(usize, u64), i64>,
    titles: BTreeMap<usize, String>,
    loans: BTreeMap<usize, Vec<usize>>,
    named_ends: BTreeMap<usize, bool>,
    end_ys: BTreeMap<(usize, u64), i64>,
}

/// The model's arrows as the walk's event kinds, for the default's
/// arrow pass (`render_given_arrows`): column to column a move, copy,
/// borrow or borrow end; to or from a call, the call's function (the
/// walk's own `Function` place for it); to the caller, `Caller`. Each
/// gets an id no walk event has. Rows are display rows.
fn model_arrow_events(
    bodies: &[SingleBody], vd: &VisualizationData, columns: &BTreeMap<(rustc_hir::def_id::DefIndex, String), (u64, f64)>,
    y_of: &dyn Fn(usize) -> Option<(usize, i64)>,
    col_dots: &BTreeMap<(rustc_hir::def_id::DefIndex, String, i64), Vec<i64>>,
    dot_ys: &BTreeMap<(rustc_hir::def_id::DefIndex, String, i64, i64), i64>,
) -> ModelArrows {
    fn functions(events: &[(usize, ExternalEvent)], out: &mut BTreeMap<String, ResourceAccessPoint>) {
        for (_, ev) in events {
            if let ExternalEvent::Branch { branches, .. } = ev {
                for branch in branches { functions(&branch.e_data, out); }
            }
            let (from, to) = ResourceAccessPoint_extract(ev);
            for ty in [from, to] {
                if let Some(rap @ ResourceAccessPoint::Function(_)) = ty.extract_rap() {
                    out.entry(rap.name().clone()).or_insert_with(|| rap.clone());
                }
            }
        }
    }
    let mut fns = BTreeMap::new();
    functions(&vd.external_events, &mut fns);
    let next_hash = vd.timelines.keys().copied().chain(fns.values().map(|f| *f.hash())).max().unwrap_or(0) + 1;
    let mut made: BTreeMap<String, u64> = BTreeMap::new();
    let mut out = Vec::new();
    let mut ends: BTreeMap<(usize, u64), i64> = BTreeMap::new();
    let mut titles: BTreeMap<usize, String> = BTreeMap::new();
    let mut loans: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut named_ends: BTreeMap<usize, bool> = BTreeMap::new();
    let mut end_ys: BTreeMap<(usize, u64), i64> = BTreeMap::new();
    let mut next_id = GIVEN_ARROW_IDS;
    for body in bodies {
        // (A call, `len()`, is never a column, even one its result is
        // bound to: `let len = v.len();` lends `v` to the call.)
        let column = |name: &str| (!name.ends_with("()")).then(|| shown(name)).flatten().and_then(|n| columns.get(&(body.function.body.index, n)))
            .and_then(|(hash, _)| vd.timelines.get(hash)).map(|t| ResourceTy::Value(t.resource_access_point.clone()));
        let is_caller = |name: &str| name == "the caller" || name == "caller" || name == "_0";
        let callee = |name: &str| name.trim_end_matches("()").to_owned();
        let mut function = |name: &str, record_call: Option<&str>, is_result: bool| {
            let name = callee(name);
            let last = |s: &str| s.rsplit("::").next().unwrap_or(s).to_owned();
            if !record_call.is_some_and(|c| last(c) == last(&name)) { return None; }
            let last_seg = last(&name);
            let named_call = !last_seg.starts_with(|c: char| c.is_uppercase()) && !name.ends_with('!');
            let mut rap = fns.get(&name).cloned().unwrap_or_else(|| {
                let next = next_hash + made.len() as u64;
                let hash = *made.entry(name.clone()).or_insert(next);
                ResourceAccessPoint::Function(crate::svg_generator::data::Function {
                    mir_result: is_result && named_call, mir_constructor: false, operator: false, call_receiver: None, receiver_has_empty_args: false,
                    inline_closure: false, callable_result: false, result_path: Vec::new(), result_is_resource: false, result_try: None,
                    name, hash, drops_arg: Default::default(), rc_call: None, cast_to: None, inside: None,
                })
            });
            if is_result && named_call {
                if let ResourceAccessPoint::Function(ref mut f) = rap {
                    if !f.mir_constructor { f.mir_result = true; }
                }
            }
            Some(ResourceTy::Value(rap))
        };
        // A parameter's value comes from the caller: the default's L into
        // its first dot.
        for (name, place) in &body.model.places {
            let Some(b) = place.boundaries.iter().find(|b| b.structure == "fn_entry" && b.effects.contains(&Fx::Init)) else { continue };
            let Some(param) = shown(name).and_then(|n| columns.get(&(body.function.body.index, n)))
                .and_then(|(hash, _)| vd.timelines.get(hash)).map(|t| t.resource_access_point.clone()) else { continue };
            let Some((r, y)) = y_of(b.row) else { continue };
            let id = next_id;
            next_id += 1;
            if let Some(x) = shown(name).and_then(|n| col_dots.get(&(body.function.body.index, n, y))).and_then(|v| v.first()) {
                ends.insert((id, *param.hash()), *x);
            }
            out.push((r, ExternalEvent::InitRefParam { param, id, own_param: None, in_pattern: None, rest: None }));
        }
        if std::env::var_os("RV3_ARROWS_DUMP").is_some() {
            for arrow in &body.model.arrows { eprintln!("RV3_ARROWS_DUMP fn {} {:?}", body.fn_line, arrow); }
            for rec in &body.model.arrow_records { eprintln!("RV3_RECORD_DUMP fn {} body {} {:?} at {:?} place {:?} label {:?} projected {} transfer {} edge {:?} call {:?} from_call {:?} via {:?} staged_branch_result {}",
                body.fn_line, rec.body, rec.arrow, rec.at, rec.place, rec.place_label, rec.projected, rec.transfer, rec.edge, rec.call, rec.from_call, rec.via, rec.staged_branch_result); }
        }
        // The calls MIR makes on each row (records at a `Call` terminator).
        let row_calls: BTreeSet<(usize, String)> = body.model.arrow_records.iter()
            .filter_map(|r| Some((arrow_row(&r.arrow), r.call.as_deref()?.rsplit("::").next()?.to_owned()))).collect();
        for arrow in &body.model.arrows {
            let recs: Vec<&crate::facts::draw_model::ArrowRecord> = body.model.arrow_records.iter().filter(|r| r.arrow == *arrow).collect();
            let record_call = recs.iter().find_map(|r| r.call.clone()).or_else(|| match arrow {
                Arrow::Borrow { holder, row, .. } if holder.ends_with("()") => {
                    let callee = holder.trim_end_matches("()");
                    let last = callee.rsplit("::").next().unwrap_or(callee).to_owned();
                    row_calls.contains(&(*row, last)).then(|| callee.to_owned())
                }
                _ => None,
            });
            // (A call's result exists only where the call returns: a
            // normal return edge, not `std::process::exit`.)
            let result_call = recs.iter().filter(|r| r.edge.is_some())
                .find_map(|r| r.from_call.clone().or_else(|| r.call.clone()));
            let rec = recs.iter().find(|r| r.from_call.is_some() || r.via.is_some() || r.call.is_some() || r.projected).or(recs.first()).copied();
            let via = recs.iter().find_map(|r| r.via.clone());
            // The place the record names, when the column it's drawn on is
            // another (a pointee `*b` drawn on `b`'s column, a field `p.a`
            // moved out of `p`), as the source writes it (`self.n`, not
            // `(*self).n`), compared with the drawn column below. A label
            // with no source form (`arr[_]`, `(opt as Some).0`) isn't named:
            // the title says it's part of the column.
            let named = rec.filter(|r| r.projected && matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. } | Arrow::Borrow { .. } | Arrow::Return { .. }))
                .and_then(|r| r.place_label.as_deref().and_then(source_place_label));
            let to_place = match arrow {
                Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. } if to.starts_with('*') => Some(to.clone()),
                _ => None,
            };

            let unique = rec.is_some_and(|r| r.transfer == "unique") || matches!(arrow, Arrow::Borrow { kind: "unique", .. });
            let (from, to) = match arrow {
                Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => (from.clone(), to.clone()),
                Arrow::Return { from, .. } => (from.clone(), "the caller".to_owned()),
                Arrow::Borrow { lender, holder, .. } => (lender.clone(), holder.clone()),
                Arrow::Release { holder: Some(holder), lender: Some(Lender::Column(l) | Lender::Deref(l)), row, .. } => {
                    let one_row = body.model.arrows.iter().any(|a| matches!(a, Arrow::Borrow { lender: ln, holder: h, row: r, .. }
                        if h == holder && r == row && shown(ln).as_deref() == Some(l.as_str())));
                    if !holder_live_at(body, holder, *row) && !one_row { continue; }
                    (holder.clone(), l.clone())
                }
                _ => continue,
            };
            // D13: an arrow to or from a call the desugaring makes (the
            // `for` loop's `into_iter`/`next`, a closure's `Fn*` dispatch,
            // `?`'s `branch`/`from_residual`, an implicit `index` or `deref`)
            // is folded into the written construct's mark; a `()` handed
            // back to the caller isn't drawn.
            let row = arrow_row(arrow);
            if [&from, &to].iter().any(|n| column(n).is_none() && protocol(body, row, n).is_some()) { continue; }
            if is_caller(&to) && column(&from).is_none() && body.model.return_is_unit { continue; }
            // (A projected place with a column of its own, `p.a`, is drawn
            // from that column; one with no column of its own, `(opt as
            // Some).0` or `o.0`, from the drawn column of its MIR place.)
            // (A pointee, `*b`, is never its reference's own column.)
            let own_column = |l: &str| !l.starts_with('*') && !l.starts_with('(') && column(l).is_some();
            let mut t2_projected = false;
            let from = match rec.filter(|_| named.is_some()).and_then(|r| r.place_label.as_ref()) {
                Some(l) if own_column(l) => l.clone(),
                _ if column(&from).is_none() => match rec.filter(|r| r.from_call.is_none())
                    .and_then(|r| r.from_columns.iter().find(|c| column(c).is_some()).cloned()) {
                    Some(base) => {
                        t2_projected = rec.is_some_and(|r| r.projected);
                        base
                    }
                    None => from,
                },
                _ => from,
            };
            let named = named.filter(|label| !matches!(arrow, Arrow::Release { .. }) && shown(&from).as_deref() != Some(label.as_str()));
            if callee(&from).ends_with('!') || callee(&to).ends_with('!') { continue; }
            let Some((r, y)) = y_of(arrow_row(arrow)) else { continue };
            let dots_of = |name: &str| shown(name).and_then(|n| col_dots.get(&(body.function.body.index, n, y)));
            let (from_dots, to_dots) = (dots_of(&from), dots_of(&to));
            if column(&from).is_some() && from_dots.is_none() || column(&to).is_some() && to_dots.is_none() { continue; }
            let from_ty = column(&from).or_else(|| function(&from, result_call.as_deref(), true));
            let to_ty = if is_caller(&to) { Some(ResourceTy::Caller) } else { column(&to).or_else(|| function(&to, record_call.as_deref(), false)) };
            let (from_name, to_name) = (from.clone(), to.clone());
            let (Some(from_base), Some(to_base)) = (from_ty, to_ty) else { continue };
            if !matches!(arrow, Arrow::Release { .. }) && from_base.extract_rap().zip(to_base.extract_rap()).is_some_and(|(a, b)| a.hash() == b.hash()) { continue; }
            let from_fn = matches!(from_base, ResourceTy::Value(ResourceAccessPoint::Function(_)));
            let to_fn = matches!(to_base, ResourceTy::Value(ResourceAccessPoint::Function(_)));
            // Distinct producer calls into the same outer call on one row
            // (`one_and_two(true, String::new(), String::new(), String::new())`)
            // each emit their own arrow.
            let count = if from_fn && to_fn {
                let distinct: BTreeSet<&str> = recs.iter()
                    .filter(|r| r.from_call.is_some() && r.call.is_some())
                    .filter_map(|r| r.at.as_deref()).collect();
                distinct.len().max(1)
            } else { 1 };
            let copy_type = |ty: &ResourceTy| ty.extract_rap().is_some_and(|rap| !rap.is_fn()
                && (rap.is_copy_owner() || matches!(rap, ResourceAccessPoint::StaticRef(_))));
            let return_reborrow = matches!(arrow, Arrow::Return { .. }) && rec.is_some_and(|r| matches!(r.transfer, "shared" | "mut"));
            let copied = matches!(arrow, Arrow::Move { .. } | Arrow::Return { .. })
                && (return_reborrow
                    || rec.is_some_and(|r| r.transfer == "copy")
                    || rec.and_then(|r| r.copy_value).unwrap_or_else(|| copy_type(&from_base)
                        || matches!(to_base, ResourceTy::Caller) && body.model.return_is_copy
                        || from_fn && copy_type(&to_base)));
            let staged = recs.iter().any(|r| r.staged_branch_result);

            // Pull syntax flags from `body.annotations` (never walk `external_events`).
            let target_callee = to_fn.then(|| callee(&to_name));
            let src_place = shown(&from_name);
            let dst_place = shown(&to_name);
            let matching_anns = |place: Option<&str>, kind: AnnKind| -> Vec<&Annotation> {
                let Some(place) = place else { return Vec::new() };
                body_annotations(body, place, row, kind)
                    .into_iter()
                    .filter(|a| ann_matches_callee(a, target_callee.as_deref()))
                    .collect()
            };
            let has_flag = |anns: &[&Annotation], field: &str| {
                anns.iter().flat_map(|a| &a.ingredients).any(|i| matches!(i, Ingredient::Syntax { field: f, value } if *f == field && value == "true"))
            };
            let str_field = |anns: &[&Annotation], field: &str| -> Option<String> {
                anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                    Ingredient::Syntax { field: f, value } if *f == field => Some(value.clone()),
                    _ => None,
                })
            };
            let break_alt_of = |anns: &[&Annotation]| -> Option<BreakAlt> {
                anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                    Ingredient::BreakAlt(alt) => Some((**alt).clone()),
                    _ => None,
                })
            };

            let is_partial = t2_projected || rec.is_some_and(|r| r.projected && r.place_label.as_deref().is_some_and(|l| l != from_name));
            for _ in 0..count {
                let (from, to) = (from_base.clone(), to_base.clone());
                let id = next_id;
                next_id += 1;
                // Each column end at its dot on the row: the pair closest
                // together between two columns, else the column's first.
                let (fx, tx) = match (from_dots, to_dots) {
                    (Some(a), Some(b)) => a.iter().flat_map(|&p| b.iter().map(move |&q| (p, q))).min_by_key(|(p, q)| (p - q).abs())
                        .map_or((None, None), |(p, q)| (Some(p), Some(q))),
                    (a, b) => (a.and_then(|v| v.first().copied()), b.and_then(|v| v.first().copied())),
                };
                if let (Some(rap), Some(x)) = (from.extract_rap(), fx) { ends.insert((id, *rap.hash()), x); }
                if let (Some(rap), Some(x)) = (to.extract_rap(), tx) { ends.insert((id, *rap.hash()), x); }
                for (name, rap, x) in [(&from_name, from.extract_rap(), fx), (&to_name, to.extract_rap(), tx)] {
                    if let (Some(n), Some(rap), Some(x)) = (shown(name), rap, x) {
                        if let Some(&dy) = dot_ys.get(&(body.function.body.index, n, y, x)) { end_ys.insert((id, *rap.hash()), dy); }
                    }
                }
                let ev = match arrow {
                    Arrow::Move { .. } | Arrow::Return { .. } if copied => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Copy);
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Init);
                        ExternalEvent::Copy {
                            from, to, is_partial,
                            into_closure: has_flag(&anns, "into_closure"),
                            closure_value: has_flag(&anns, "closure_value"),
                            into_ctor: str_field(&anns, "into_ctor").or_else(|| str_field(&dst_anns, "into_ctor")),
                            pointee: None,
                            id,
                            break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                            of_const: str_field(&anns, "of_const"),
                        }
                    }
                    Arrow::Move { .. } | Arrow::Return { .. } => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Move);
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Init);
                        let carried_with = str_field(&anns, "carried_with")
                            .and_then(|s| s.split_once(':').map(|(a, b)| (a.to_owned(), b.to_owned())));
                        let loop_head = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::LoopHead(h) => Some(h.clone()),
                            _ => None,
                        }).unwrap_or_default();
                        let via_try = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::ViaTry(t) => Some(*t),
                            _ => None,
                        });
                        ExternalEvent::Move {
                            carried_with, from, to, is_partial,
                            into_closure: has_flag(&anns, "into_closure"),
                            loop_head,
                            via_try,
                            id,
                            break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                            break_out: has_flag(&anns, "break_out"),
                            closure_value: has_flag(&anns, "closure_value"),
                        }
                    }
                    Arrow::Copy { .. } => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Copy);
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Init);
                        ExternalEvent::Copy {
                            from, to, is_partial,
                            into_closure: has_flag(&anns, "into_closure"),
                            closure_value: has_flag(&anns, "closure_value"),
                            into_ctor: str_field(&anns, "into_ctor").or_else(|| str_field(&dst_anns, "into_ctor")),
                            pointee: None,
                            id,
                            break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                            of_const: str_field(&anns, "of_const"),
                        }
                    }
                    Arrow::Borrow { lender, kind, .. } if to_fn && *kind == "mut" => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: true });
                        let is_reborrow = from.is_ref() && (lender.starts_with('*') || rec.and_then(|r| r.place_label.as_deref()).is_some_and(|l| l.starts_with('*')));
                        let of_ref_var = from.is_ref() && !is_reborrow && rec.and_then(|r| r.place_label.as_deref()).is_some_and(|l| l == from.name());
                        let implicit = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Implicit(imp) => Some(imp.clone()),
                            _ => None,
                        }).unwrap_or(crate::svg_generator::data::ImplicitRef::No);
                        let deep = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Deep(d) => Some((**d).clone()),
                            _ => None,
                        });
                        let result_keeps_borrow = has_flag(&anns, "result_keeps_borrow");
                        // A borrow that outlives the call (e.g., `iter_mut` / `deref_mut`
                        // feeding an iterator or returned ref) does NOT end when the call returns.
                        let released_later = body.model.arrows.iter().any(|a| matches!(a,
                            Arrow::Release { lender: Some(Lender::Column(l) | Lender::Deref(l)), row: rr, .. }
                            if *rr > row && l == &from_name));
                        let ends_at_call = !result_keeps_borrow && !released_later;
                        ExternalEvent::PassByMutableReference {
                            manually_takes: has_flag(&anns, "manually_takes"),
                            terminal: None, from, to, is_reborrow, ends_at_call,
                            implicit, stored_in: Default::default(),
                            result_keeps_borrow,
                            break_alt: break_alt_of(&anns),
                            of_ref_var, deep, id,
                        }
                    }
                    Arrow::Borrow { lender, .. } if to_fn => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: false });
                        let is_reborrow = from.is_ref() && (lender.starts_with('*') || rec.and_then(|r| r.place_label.as_deref()).is_some_and(|l| l.starts_with('*')));
                        let of_ref_var = from.is_ref() && !is_reborrow && rec.and_then(|r| r.place_label.as_deref()).is_some_and(|l| l == from.name());
                        let implicit = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Implicit(imp) => Some(imp.clone()),
                            _ => None,
                        }).unwrap_or(crate::svg_generator::data::ImplicitRef::No);
                        let deep = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Deep(d) => Some((**d).clone()),
                            _ => None,
                        });
                        ExternalEvent::PassByStaticReference {
                            from, to, implicit,
                            refcell_borrow_mut: has_flag(&anns, "refcell_borrow_mut"),
                            pointee_interior_mut: has_flag(&anns, "pointee_interior_mut"),
                            stored_in: Default::default(),
                            result_keeps_borrow: has_flag(&anns, "result_keeps_borrow"),
                            break_alt: break_alt_of(&anns),
                            still_borrowed_by: Vec::new(),
                            of_ref_var, deep, id,
                        }
                    }
                    Arrow::Borrow { lender, kind, .. } if *kind == "mut" => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: true });
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Borrow { mutable: true });
                        let is_reborrow = from.is_ref() && (lender.starts_with('*') || rec.and_then(|r| r.place_label.as_deref()).is_some_and(|l| l.starts_with('*')));
                        let of_ref_var = from.is_ref() && !is_reborrow && rec.and_then(|r| r.place_label.as_deref()).is_some_and(|l| l == from.name());
                        let via = anns.iter().chain(&dst_anns).flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Via(v) => Some((**v).clone()),
                            _ => None,
                        });
                        ExternalEvent::MutableBorrow {
                            from, to, is_partial, is_reborrow,
                            break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                            via, id, of_ref_var,
                        }
                    }
                    Arrow::Borrow { lender, .. } => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: false });
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Borrow { mutable: false });
                        let is_reborrow = from.is_ref() && (lender.starts_with('*') || rec.and_then(|r| r.place_label.as_deref()).is_some_and(|l| l.starts_with('*')));
                        let of_ref_var = from.is_ref() && !is_reborrow && rec.and_then(|r| r.place_label.as_deref()).is_some_and(|l| l == from.name());
                        let via = anns.iter().chain(&dst_anns).flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Via(v) => Some((**v).clone()),
                            _ => None,
                        });
                        ExternalEvent::StaticBorrow {
                            from, to, is_partial, is_reborrow,
                            break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                            via, id, of_ref_var,
                        }
                    }
                    Arrow::Release { lender, loan, .. } => {
                        loans.insert(id, vec![*loan]);
                        let loan_info = vd.state_table.loan(body.function, *loan);
                        // A loan of the reference column itself (its slot), not of
                        // what it points to: the model's `Lender::Column`.
                        let of_ref_var = matches!(lender, Some(Lender::Column(_))) && to.is_ref();
                        if let Some(info) = loan_info {
                            if info.runs && info.whole.contains(&to.name()) {
                                let same_row_lenders: BTreeSet<&str> = body.model.arrows.iter().filter_map(|a| match a {
                                    Arrow::Release { holder: Some(h), lender: Some(Lender::Column(l) | Lender::Deref(l)), row: rr, .. }
                                        if *rr == row && h == &from_name => Some(l.as_str()),
                                    _ => None,
                                }).collect();
                                let holder_cell = place_cell_before(body, &vd.state_table, &from_name, row);
                                let multi_source = same_row_lenders.len() > 1
                                    || holder_cell.is_some_and(|c| c.holds.len() > 1)
                                    || (!of_ref_var && holder_cell.is_some_and(|c| c.borrowed_from.len() > 1));
                                let lender_cell = place_cell_before(body, &vd.state_table, &to.name(), row);
                                let lender_multi = lender_cell
                                    .and_then(|c| c.holder_sources.get(&from_name))
                                    .is_some_and(|s| s.len() > 1);
                                let definite = !multi_source && !lender_multi
                                    && info.issued_on.is_none()
                                    && (info.direct_holder.as_deref() == Some(from_name.as_str())
                                        || info.direct_holders.iter().any(|h| h == &from_name));
                                named_ends.insert(id, definite);
                            } else if let Some(proj) = &info.projected {
                                let kind = crate::svg_generator::hover_messages::loan_kind_word(info)
                                    .map_or(String::new(), |k| format!(" {k}"));
                                titles.insert(
                                    id,
                                    format!(
                                        "{}'s{kind} borrow of {} ends",
                                        styled_name_html(&from.name()),
                                        crate::svg_generator::hover_messages::projected_place_html(proj),
                                    ),
                                );
                            }
                        }
                        if body.loan_kinds.get(loan).copied().unwrap_or(false) {
                            ExternalEvent::MutableDie {
                                from, to, slot: 0, id, static_lender: None, still_borrowed_by: Vec::new(), of_ref_var, exhaustion: Vec::new(),
                            }
                        } else {
                            ExternalEvent::StaticDie {
                                from, to, slot: 0, id, static_lender: None, still_borrowed_by: Vec::new(), of_ref_var, exhaustion: Vec::new(),
                            }
                        }
                    }
                };
                // A closure's unique capture (`&uniq`, rustc's kind for a
                // closure writing through a `&mut` it captures) isn't an
                // ordinary shared borrow.
                // Never leak MIR downcast syntax like `(opt as Some).0` into tooltips.
                let named = named.clone().filter(|l| !own_column(l) && !l.starts_with('(') && !l.contains(" as "));
                let named = named.or_else(|| to_place.is_some().then(|| ResourceAccessPoint_extract(&ev).0.name()));
                if unique && staged {
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    let src = named.unwrap_or_else(|| from_ty.name());
                    let dst = to_place.clone().unwrap_or_else(|| to_ty.name());
                    titles.insert(id, format!(
                        "This branch's value uniquely captures {}; it is stored in {} after the branches join",
                        styled_name_html(&src), styled_name_html(&dst)
                    ));
                } else if unique {
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    titles.insert(id, crate::svg_generator::hover_messages::unique_closure_capture(from_ty, to_ty));
                } else if staged && matches!(&ev, ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. } | ExternalEvent::Move { .. } | ExternalEvent::Copy { .. }) {
                    // D1: this arm writes into a staging value; the visible
                    // destination receives the selected value only at the common
                    // MIR assignment after the branches join.
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    let src = named.unwrap_or_else(|| from_ty.name());
                    let dst = to_place.clone().unwrap_or_else(|| to_ty.name());
                    let src_html = styled_name_html(&src);
                    let dst_html = styled_name_html(&dst);
                    let what = if to_ty.extract_rap().is_some_and(|r| r.is_ref()) { "reference" } else { "value" };
                    let title = match &ev {
                        ExternalEvent::MutableBorrow { .. } =>
                            format!("This branch's {what} mutably borrows {src_html}; it is stored in {dst_html} after the branches join"),
                        ExternalEvent::StaticBorrow { .. } =>
                            format!("This branch's {what} immutably borrows {src_html}; it is stored in {dst_html} after the branches join"),
                        ExternalEvent::Move { .. } | ExternalEvent::Copy { .. } if from_ty.extract_rap().is_some_and(|r| r.is_fn()) =>
                            format!("The call to {src_html} supplies the branch result. The assignment to {dst_html} takes place after the branches join."),
                        ExternalEvent::Move { .. } =>
                            format!("{src_html} is moved into the branch result. The assignment to {dst_html} takes place after the branches join."),
                        ExternalEvent::Copy { .. } =>
                            format!("{src_html} is copied into the branch result. The assignment to {dst_html} takes place after the branches join."),
                        _ => unreachable!(),
                    };
                    titles.insert(id, title);
                } else if return_reborrow {
                    let (from_ty, _) = ResourceAccessPoint_extract(&ev);
                    let kind = if rec.is_some_and(|r| r.transfer == "mut") { "a mutable reference" } else { "a reference" };
                    let target = styled_name_html(&named.clone().unwrap_or_else(|| from_ty.name()));
                    let through = styled_name_html(&from_ty.name());
                    let title = match &via {
                        Some(v) => format!("{kind} into {target} (from {}), reborrowed through {through}, is returned to the caller; the data it points to is not copied", styled_name_html(v)),
                        None => format!("{kind} to {target}, reborrowed through {through}, is returned to the caller; the data it points to is not copied"),
                    };
                    titles.insert(id, title);
                } else if let (Arrow::Borrow { .. }, Some(v)) = (arrow, &via) {
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    let what = match &ev {
                        ExternalEvent::MutableBorrow { .. } | ExternalEvent::PassByMutableReference { .. } => "Mutable borrow",
                        _ => "Immutable borrow",
                    };
                    let source = styled_name_html(&named.clone().unwrap_or_else(|| from_ty.name()));
                    let to_name = to_place.clone().unwrap_or_else(|| to_ty.name());
                    titles.insert(id, format!("{what} from {source} to {} (via {})", styled_name_html(&to_name), styled_name_html(v)));
                } else if let Some(place) = named {
                    let what = match &ev {
                        ExternalEvent::Copy { .. } => "Copy",
                        ExternalEvent::Move { .. } => "Move",
                        ExternalEvent::MutableBorrow { .. } | ExternalEvent::PassByMutableReference { .. } => "Mutable borrow",
                        _ => "Immutable borrow",
                    };
                    let (_, to_ty) = ResourceAccessPoint_extract(&ev);
                    let to_name = if matches!(to_ty, ResourceTy::Caller) { "the caller".to_owned() } else { to_place.clone().unwrap_or_else(|| to_ty.name()) };
                    titles.insert(id, format!("{what} from {} to {}", styled_name_html(&place), styled_name_html(&to_name)));
                }
                out.push((r, ev));
            }
        }
    }
    ModelArrows { events: out, ends, titles, loans, named_ends, end_ys }
}

/// A MIR place label as the student writes it: a field reached through a
/// reference, `(*self).n`, is `self.n` (auto-deref). A label with a
/// downcast, `(opt as Some).0`, or an unknown index, `arr[_]`, has no
/// source form; a pointee keeps its label (`*slots[_]` is not part of
/// `slots`).
fn source_place_label(label: &str) -> Option<String> {
    if label.contains("[_]") { return label.starts_with('*').then(|| label.to_owned()); }
    let Some(rest) = label.strip_prefix("(*") else { return (!label.starts_with('(')).then(|| label.to_owned()) };
    let (base, path) = rest.split_once(')')?;
    (!base.is_empty() && base.chars().all(|c| c.is_alphanumeric() || c == '_') && path.starts_with('.') && !path.contains(['(', ' ']))
        .then(|| format!("{base}{path}"))
}

/// D13 presentation of protocol tags established at MIR call occurrences.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Protocol { ForLoop, Call, Try, Index, Deref }

fn protocol(body: &SingleBody, line: usize, callee: &str) -> Option<Protocol> {
    let callee = callee.trim_end_matches("()");
    let last = callee.rsplit("::").next().unwrap_or(callee);
    // The model's tag (A's `ArrowRecord::protocol` / `from_protocol`, from the
    // call's lang item) decides where there is one: a call on this row to this callee.
    let mut tag = None;
    for r in body.model.arrow_records.iter().filter(|r| arrow_row(&r.arrow) == line) {
        if r.call.as_deref().is_some_and(|c| c.rsplit("::").next() == Some(last)) {
            tag = tag.or(match r.protocol {
                Some("for-loop") => Some(Protocol::ForLoop),
                Some("try") => Some(Protocol::Try),
                Some("closure-call") => Some(Protocol::Call),
                Some("deref") => Some(Protocol::Deref),
                Some("index") => Some(Protocol::Index),
                _ => None,
            });
        }
        if r.from_call.as_deref().is_some_and(|c| c.rsplit("::").next() == Some(last)) {
            tag = tag.or(match r.from_protocol {
                Some("for-loop") => Some(Protocol::ForLoop),
                Some("try") => Some(Protocol::Try),
                Some("closure-call") => Some(Protocol::Call),
                Some("deref") => Some(Protocol::Deref),
                Some("index") => Some(Protocol::Index),
                _ => None,
            });
        }
    }
    tag
}

/// A holder is live at `row` while its place has a value on some leg
/// just before it (the rule for a release arrow's start, After round B).
fn holder_live_at(body: &SingleBody, holder: &str, row: usize) -> bool {
    // (The model's own rule for the release's holder, `live_within`: a
    // binding whose whole life is the release's row holds it there.)
    shown(holder).and_then(|h| body.model.places.get(&h)).is_some_and(|place| place.live_within.contains(&row) || place.legs.values()
        .any(|ivs| ivs.iter().filter(|iv| iv.from < row).max_by_key(|iv| iv.from).is_some_and(|iv| has_value(&iv.state))))
}

/// The last row before `row` where a holder is used: its last boundary
/// with an effect (a loan given or taken, a move, a copy), else the end
/// of its last observation with a value (D12).
fn holder_last_use(body: &SingleBody, holder: &str, row: usize) -> Option<usize> {
    let place = body.model.places.get(&shown(holder)?)?;
    place.boundaries.iter()
        .filter(|b| b.row < row && b.effects.iter().any(|e| !matches!(e, Fx::BorrowEnd | Fx::HoldEnd | Fx::ScopeEnd | Fx::StorageDead | Fx::Drop)))
        .map(|b| b.row).max()
        .or_else(|| place.legs.values().flatten().filter(|iv| iv.to < row && has_value(&iv.state)).map(|iv| iv.to).max())
}

/// `(branch key, arm index)` of each component of a leg label.
fn leg_arms(leg: &str) -> Vec<(String, usize)> {
    leg.split('/').filter(|c| !c.is_empty()).filter_map(|c| {
        let (branch, index) = c.rsplit_once('.')?;
        Some((branch.to_owned(), index.parse().ok()?))
    }).collect()
}

fn state_of(rap: &ResourceAccessPoint, p: &Permission) -> State {
    if p.init == "maybe" {
        State::FullPrivilege { s: LineState::Uninit }
    } else if p.mutable {
        State::RevokedPrivilege { to: ResourceTy::Anonymous, borrow_to: ResourceTy::Anonymous, prev_state: Box::new(State::FullPrivilege { s: LineState::Full }) }
    } else if p.shared || matches!(rap, ResourceAccessPoint::StaticRef(_)) {
        // Lent shared, or a shared reference: read-only.
        State::PartialPrivilege { s: LineState::Full }
    } else {
        State::FullPrivilege { s: LineState::Full }
    }
}

/// What a column holds, for the sentences: a resource (a value that
/// needs drop) or a value.
fn noun(rap: &ResourceAccessPoint) -> &'static str {
    if rap.holds_value() { "value" } else { "resource" }
}

/// Column metadata index per compiler body for `titles::ColumnIndex`
/// (registered columns only; never reads `vd.timelines` history).
struct BodyColumns<'a> {
    entries: Vec<(rustc_hir::def_id::DefId, &'a ResourceAccessPoint)>,
}

impl<'a> BodyColumns<'a> {
    fn from_registration(vd: &'a VisualizationData) -> Self {
        let entries = vd
            .timelines
            .iter()
            .filter_map(|(hash, tl)| {
                let start = vd.fn_source_lines.get(hash)?;
                Some((start.body, &tl.resource_access_point))
            })
            .collect();
        Self { entries }
    }
}

impl ColumnIndex for BodyColumns<'_> {
    fn column_in_body(&self, body: rustc_hir::def_id::DefId, name: &str) -> Option<&ResourceAccessPoint> {
        self.entries.iter().find_map(|&(b, r)| (b == body && r.name() == name).then_some(r))
    }

    fn other_column_in_body(&self, body: rustc_hir::def_id::DefId, name: &str, exclude_hash: u64) -> Option<&ResourceAccessPoint> {
        self.entries
            .iter()
            .find_map(|&(b, r)| (b == body && r.name() == name && *r.hash() != exclude_hash).then_some(r))
    }

    fn has_mutref_in_body(&self, body: rustc_hir::def_id::DefId, name: &str) -> bool {
        self.entries
            .iter()
            .any(|&(b, r)| b == body && r.is_mutref() && r.name() == name)
    }

    fn unique_temp_root(&self, body: rustc_hir::def_id::DefId, local: rustc_middle::mir::Local) -> Option<&ResourceAccessPoint> {
        let mut roots = self
            .entries
            .iter()
            .filter_map(|&(b, r)| (b == body && r.is_temporary() && r.owner_local() == Some(local)).then_some(r));
        let root = roots.next()?;
        roots.next().is_none().then_some(root)
    }
}

fn resolve_cell<'a>(
    table: &'a StateTable,
    function: FunctionStart,
    column: RowPlanColumn<'_>,
    cref: CellRef,
) -> Option<ObservedCell<'a>> {
    match cref {
        CellRef::Point(pt) => table.row_plan_cell(function, column, pt),
        CellRef::Join(branch) => table.row_plan_join(function, column, branch),
    }
}

/// Resolves the `StateTable` `ObservedCell` matching a stroke's `(leg, row, state)`.
#[allow(clippy::too_many_arguments)]
fn stroke_cell<'a>(
    body: &SingleBody,
    table: &'a StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &str,
    row: usize,
    state: &Permission,
    lane_of: &dyn Fn(&str, usize) -> String,
    entering: bool,
    gives_value: bool,
) -> Option<ObservedCell<'a>> {
    let locals = (!place.locals.is_empty()).then_some(&place.locals);
    let col = RowPlanColumn {
        name: rap.name(),
        local: place.locals.iter().copied().next().filter(|_| place.locals.len() == 1),
        locals,
        synthetic: None,
    };
    let matches_state = |obs: ObservedCell<'a>| permission_of(obs.cell) == *state;
    // 1. A branch joining at `row` on this leg.
    for (key, (_, join)) in &body.branches {
        if *join == Some(row) && !leg_arms(leg).iter().any(|(b, _)| b == key) {
            if let Some(&branch) = body.branch_hirs.get(key) {
                if let Some(obs) = table.row_plan_join(body.function, col, branch).filter(|&o| matches_state(o)) {
                    return Some(obs);
                }
            }
        }
    }
    // 2. Observations on legs mapped to `leg` at or before `row`, preferring
    //    exact row and exact leg.
    let mut best: Option<((bool, bool, usize), ObservedCell<'a>)> = None;
    for ((l, r), &cref) in &place.cell_after {
        if *r > row || lane_of(l, *r) != leg { continue; }
        let Some(obs) = resolve_cell(table, body.function, col, cref) else { continue };
        if !matches_state(obs) { continue; }
        let rank = (*r == row, l == leg, *r);
        if best.as_ref().is_none_or(|(b, _)| rank > *b) {
            best = Some((rank, obs));
        }
    }
    if let Some((_, obs)) = best { return Some(obs); }
    // 3. Entering an arm from its fork, or a dot giving the value on `row`:
    //    first observation after `row` on this leg (or its input at entry).
    if entering || gives_value {
        let mut first: Option<(usize, ObservedCell<'a>)> = None;
        for ((l, r), &pt) in &place.cell_before {
            if *r <= row || lane_of(l, *r) != leg { continue; }
            let Some(obs) = table.row_plan_cell(body.function, col, pt) else { continue };
            if !matches_state(obs) { continue; }
            if first.as_ref().is_none_or(|(b, _)| *r < *b) { first = Some((*r, obs)); }
        }
        if let Some((_, obs)) = first { return Some(obs); }
        for ((l, r), &cref) in &place.cell_after {
            if *r <= row || lane_of(l, *r) != leg { continue; }
            let Some(obs) = resolve_cell(table, body.function, col, cref) else { continue };
            if !matches_state(obs) { continue; }
            if first.as_ref().is_none_or(|(b, _)| *r < *b) { first = Some((*r, obs)); }
        }
        if let Some((_, obs)) = first { return Some(obs); }
    }
    // 4. Ancestor leg at or before `row` (an arm entering with its parent's state).
    let mut prefix = leg;
    while !prefix.is_empty() {
        prefix = prefix.rsplit_once('/').map_or("", |(p, _)| p);
        let mut anc: Option<((bool, usize), ObservedCell<'a>)> = None;
        for ((l, r), &cref) in &place.cell_after {
            if *r > row || lane_of(l, *r) != prefix { continue; }
            let Some(obs) = resolve_cell(table, body.function, col, cref) else { continue };
            if !matches_state(obs) { continue; }
            let rank = (l == prefix, *r);
            if anc.as_ref().is_none_or(|(b, _)| rank > *b) { anc = Some((rank, obs)); }
        }
        if let Some((_, obs)) = anc { return Some(obs); }
    }
    // 5. Any branch join at or before `row` matching the state (e.g. a carried join).
    let mut best_join: Option<(usize, ObservedCell<'a>)> = None;
    for (key, (_, join)) in &body.branches {
        let Some(j) = *join else { continue };
        if j > row { continue; }
        let Some(&branch) = body.branch_hirs.get(key) else { continue };
        let Some(obs) = table.row_plan_join(body.function, col, branch) else { continue };
        if !matches_state(obs) { continue; }
        if best_join.as_ref().is_none_or(|(b, _)| j > *b) { best_join = Some((j, obs)); }
    }
    if let Some((_, obs)) = best_join { return Some(obs); }
    // 6. Any leg's cell at `row` (or nearest before `row`) matching `state`.
    let mut any: Option<((bool, usize), ObservedCell<'a>)> = None;
    for ((_, r), &cref) in &place.cell_after {
        if *r > row { continue; }
        let Some(obs) = resolve_cell(table, body.function, col, cref) else { continue };
        if !matches_state(obs) { continue; }
        let rank = (*r == row, *r);
        if any.as_ref().is_none_or(|(b, _)| rank > *b) { any = Some((rank, obs)); }
    }
    any.map(|(_, obs)| obs)
}

/// Fallback stroke sentence from `Permission` alone (no `had_value` cause guess).
fn fallback_permission_title(rap: &ResourceAccessPoint, p: &Permission) -> String {
    use crate::svg_generator::hover_messages as hm;
    let name = rap.name();
    let n = styled_name_html(name);
    if p.init == "maybe" {
        return hm::state_maybe(name, None);
    }
    if p.partial || p.init == "partly" {
        return format!("Part of {n} was moved out, so {n} can't be used as a whole");
    }
    if p.mutable {
        return hm::state_resource_revoked(name);
    }
    if p.shared {
        return hm::state_partial_privilege(name, rap.holds_value());
    }
    match rap {
        ResourceAccessPoint::StaticRef(_) => hm::state_static_ref_full_privilege(name, rap.points_to_copy()),
        ResourceAccessPoint::MutRef(_) => hm::state_mut_ref_full_privilege(name, rap.points_to_copy()),
        _ if rap.is_copy_owner() => hm::state_full_privilege_copyable(name),
        _ if rap.is_plain_value() => hm::state_full_privilege_value(name),
        _ => hm::state_full_privilege(name),
    }
}

/// Cell-driven stroke title via the shared `titles::planned_segment` path.
#[allow(clippy::too_many_arguments)]
fn stroke_title(
    body: &SingleBody,
    vd: &VisualizationData,
    columns: &BodyColumns<'_>,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &str,
    row: usize,
    state: &Permission,
    shown_state: &State,
    lane_of: &dyn Fn(&str, usize) -> String,
    entering: bool,
    gives_value: bool,
) -> String {
    let table = &vd.state_table;
    let obs = stroke_cell(body, table, place, rap, leg, row, state, lane_of, entering, gives_value);
    let title = if let Some(obs) = obs {
        let unreached = vd
            .approx_notes
            .iter()
            .any(|note| matches!(note, ApproxNote::UnreachedValue { hash } if hash == rap.hash()));
        let captures = table.closure_captures(body.function, rap.name()).unwrap_or(0);
        let cell_opt = obs.cell.ok();
        let fallback = |st: &State, _with_row: bool| {
            titles::model_owner_fallback_title(rap, st, table, body.function, captures, cell_opt)
        };
        let side = SideFacts::for_model(unreached, &fallback);
        let arm = !leg.is_empty();
        titles::planned_segment(
            rap,
            table,
            Some(body.function),
            Some(row),
            shown_state.clone(),
            obs.cell,
            arm,
            false,
            columns,
            &side,
            &|name| obs.related(name),
        )
        .map(|(_, t)| t)
        .filter(|t| !t.is_empty())
        .or_else(|| {
            let cell = obs.cell.ok()?;
            (cell.init == crate::facts::table::Init::Partly)
                .then(|| titles::partly_moved_cell_title(rap, table, body.function, row, cell, &|n| obs.related(n)))
                .flatten()
        })
        .unwrap_or_else(|| fallback_permission_title(rap, state))
    } else {
        fallback_permission_title(rap, state)
    };
    if table.segment_never_runs(body.function, row) {
        titles::unreachable_title(true, &title)
    } else {
        title
    }
}

/// Display name of a fact place: a call result `f()` reads as `f`.
fn shown(name: &str) -> Option<String> {
    if name.starts_with('<') || name.starts_with('_') && name[1..].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(name.trim_end_matches("()").trim_start_matches('*').to_owned())
}

/// Renders a `Note`-kind annotation's `ExternalEvent` via `hover_messages`.
fn note_annotation_text(ev: &ExternalEvent) -> Option<String> {
    use crate::svg_generator::hover_messages as hm;
    Some(match ev {
        ExternalEvent::TiedParamNote { ro, lifetime, inputs, .. } => {
            hm::event_dot_tied_param_note(ro.name(), lifetime, *inputs)
        }
        ExternalEvent::ReslicedInPlace { ro, lender, mutable, part, .. } => {
            hm::event_dot_resliced_in_place(ro.name(), lender, *mutable, *part)
        }
        ExternalEvent::DeadElseNote { ro, .. } => hm::event_dot_dead_else_note(ro.name()),
        ExternalEvent::DeadLoanNote { lender, borrower, repoint, .. } => {
            hm::event_dot_dead_loan_note(lender, borrower, *repoint)
        }
        ExternalEvent::ChainFailAssign { ro, place, drops_old, path, .. } => {
            let rc = if place.is_some() { None } else { ro.rc_drop() };
            hm::event_dot_chain_fail_assign(place.as_ref().unwrap_or(ro.name()), *drops_old, rc, *path)
        }
        ExternalEvent::ChainFailUse { ro, uses, definite, path, .. } => {
            hm::event_dot_chain_fail_use(ro.name(), uses, *definite, *path, ro.is_ref(), ro.points_to_copy())
        }
        ExternalEvent::LoopExitKept { ro, reassigned, .. } => {
            hm::event_dot_loop_exit_kept(ro.name(), *reassigned, ro.holds_value())
        }
        ExternalEvent::LoopMaybeInit { ro, nested: true, .. } => {
            hm::event_dot_loop_maybe_init_nested(ro.name(), ro.holds_value(), ro.is_mut())
        }
        ExternalEvent::LoopMaybeInit { ro, before_loop, prior_assignment, .. } => {
            hm::event_dot_loop_maybe_init(ro.name(), ro.holds_value(), ro.is_mut(), None, *before_loop, *prior_assignment)
        }
        _ => return None,
    })
}

/// Pending dot collected across all columns so `titles::apply_approx_notes`
/// attaches loop one-pass notes and other `ApproxNote`s before SVG emission.
struct SingleDot {
    hash: u64,
    x: i64,
    y: i64,
    owner_key: i64,
    is_member: bool,
    var: String,
    row: usize,
    events: Vec<&'static str>,
    lines: Vec<String>,
    drop: bool,
    notes: Vec<titles::DotNote>,
    never_initialized: bool,
}

impl titles::ApproxDot for SingleDot {
    fn hash(&self) -> u64 { self.hash }
    fn x(&self) -> i64 { self.x }
    fn row(&self) -> usize { self.row }
    fn is_event(&self) -> bool { true }
    fn events(&self) -> &[&'static str] { &self.events }
    fn operation_ids(&self) -> &[usize] { &[] }
    fn projected_access(&self) -> bool { false }
    fn push_note(&mut self, note: titles::DotNote) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }
    fn mark_never_initialized(&mut self) {
        self.never_initialized = true;
    }
}

struct Ctx<'a> {
    body: &'a SingleBody,
    table: &'a StateTable,
    rap: &'a ResourceAccessPoint,
    place: &'a crate::facts::draw_model::PlaceModel,
}

impl<'a> Ctx<'a> {
    fn column_key(&self) -> RowPlanColumn<'_> {
        let locals = (!self.place.locals.is_empty()).then_some(&self.place.locals);
        RowPlanColumn {
            name: self.rap.name(),
            local: self.place.locals.iter().copied().next().filter(|_| self.place.locals.len() == 1),
            locals,
            synthetic: None,
        }
    }

    fn cell_before_at(&self, leg: &str, row: usize) -> Option<ObservedCell<'a>> {
        let col = self.column_key();
        if let Some(&pt) = self.place.cell_before.get(&(leg.to_owned(), row)) {
            if let Some(obs) = self.table.row_plan_cell(self.body.function, col, pt) {
                return Some(obs);
            }
        }
        if let Some((_, &pt)) = self.place.cell_before.iter().find(|((_, r), _)| *r == row) {
            if let Some(obs) = self.table.row_plan_cell(self.body.function, col, pt) {
                return Some(obs);
            }
        }
        self.place.cell_after.iter()
            .filter(|((l, r), _)| *r < row && (l == leg || l.is_empty() || leg.starts_with(&format!("{l}/"))))
            .max_by_key(|((l, r), _)| (*r, l == leg))
            .and_then(|(_, &cref)| resolve_cell(self.table, self.body.function, col, cref))
    }

    fn cell_after_at(&self, leg: &str, row: usize) -> Option<ObservedCell<'a>> {
        let col = self.column_key();
        if let Some(&cref) = self.place.cell_after.get(&(leg.to_owned(), row)) {
            if let Some(obs) = resolve_cell(self.table, self.body.function, col, cref) {
                return Some(obs);
            }
        }
        self.place.cell_after.iter()
            .filter(|((_, r), _)| *r == row)
            .find_map(|(_, &cref)| resolve_cell(self.table, self.body.function, col, cref))
    }

    /// The walk's annotations for this place's effect on `row`: by the
    /// effect's HIR ancestry (nearest first), else by row.
    fn annotations(&self, row: usize, kind: AnnKind) -> Vec<&Annotation> {
        let name = self.rap.name();
        let mine = |a: &&Annotation| a.key.place == *name && a.key.kind.same_effect(kind);
        if let Some(hirs) = self.body.boundary_hirs.get(&(name.clone(), row)) {
            for hir in hirs {
                let found: Vec<_> = self.body.annotations.iter().filter(mine).filter(|a| a.key.hir == *hir).collect();
                if !found.is_empty() { return found; }
            }
        }
        self.body.annotations.iter().filter(mine).filter(|a| a.line == row).collect()
    }

    fn macro_or_callee(&self, row: usize, kind: AnnKind) -> Option<(String, bool)> {
        self.annotations(row, kind).into_iter().flat_map(|a| a.ingredients.iter()).find_map(|i| match i {
            Ingredient::Macro(m) => Some((m.clone(), true)),
            Ingredient::Callee(c) => Some((c.clone(), false)),
            _ => None,
        })
    }

    fn arrows_at(&self, row: usize) -> impl Iterator<Item = &Arrow> {
        self.body.model.arrows.iter().filter(move |a| arrow_row(a) == row)
    }

    /// D13: the desugared call (not written on the row) whose result the
    /// place receives on `row`.
    fn init_protocol(&self, row: usize) -> Option<Protocol> {
        let name = self.rap.name();
        self.arrows_at(row).find_map(|a| match a {
            Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } if to == name
                && !self.body.model.places.contains_key(from) => protocol(self.body, row, from),
            _ => None,
        })
    }

    /// A change on the place that a fact on one of its parts explains
    /// (`Attachment::Place`) and that leaves it partly moved: a field or
    /// payload moved out of it (`Some(s) =>`). Gives where that part went,
    /// from the arrow record at the boundary's MIR location, if it names it.
    fn part_moved_out(&self, b: &ModelBoundary) -> Option<Option<String>> {
        if !b.effects.is_empty() || b.attachment != Some(crate::facts::draw_model::Attachment::Place) || !b.changed { return None; }
        let ivs = self.place.legs.get(&b.leg)?;
        let before = ivs.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| iv.from)?;
        let after = ivs.iter().filter(|iv| iv.from == b.row).last()?;
        if before.state.init != "own" || before.state.partial || !after.state.partial || !has_value(&after.state) { return None; }
        let at = b.at.map(|at| format!("{at:?}"));
        Some(self.body.model.arrow_records.iter().find_map(|r| match &r.arrow {
            Arrow::Move { to, .. } if r.projected && r.at == at && at.is_some() => shown(to),
            _ => None,
        }))
    }

    fn released_kinds(&self, row: usize, name: &str, lender: bool) -> BTreeSet<bool> {
        released_loan_kinds(&self.body.model.arrows, &self.body.loan_kinds, row, name, lender)
    }

    /// Projected moves out of `name` on `row` (e.g. `*b`, `arr[0]`, `(opt as Some).0`),
    /// from `Cell::why` (`Why::FieldMoved`) and `ArrowRecord.projected`.
    fn projected_moves_at(&self, row: usize, after_cell: Option<&crate::facts::table::Cell>) -> Vec<(String, Option<String>)> {
        use crate::facts::table::Why;
        let name = self.rap.name();
        let mut out: Vec<(String, Option<String>)> = Vec::new();
        if let Some(cell) = after_cell {
            for w in &cell.why {
                if let Why::FieldMoved { field, to } = w {
                    let dest = (!to.is_empty()).then(|| to.clone());
                    if !out.iter().any(|(f, _)| f == field) {
                        out.push((field.clone(), dest));
                    }
                }
            }
        }
        let deref_self = format!("*{name}");
        let dot_prefix = format!("{name}.");
        let idx_prefix = format!("{name}[");
        let enum_prefix = format!("({name} as ");
        for rec in &self.body.model.arrow_records {
            if arrow_row(&rec.arrow) != row || !rec.projected { continue; }
            let Arrow::Move { from, to, .. } = &rec.arrow else { continue };
            let Some(label) = rec.place_label.as_deref() else { continue };
            let is_sub = label == deref_self
                || label.starts_with(&dot_prefix)
                || label.starts_with(&idx_prefix)
                || label.starts_with(&enum_prefix)
                || shown(from).as_deref() == Some(name.as_str()) && label != name.as_str();
            if is_sub && !label.starts_with('(') && !out.iter().any(|(f, _)| f == label) {
                let dest = if to == "_0" || to == "the caller" { Some("<return>".to_owned()) } else { shown(to) };
                out.push((label.to_owned(), dest));
            }
        }
        out
    }

    /// The dot's event names (`data-rv-event`), sentences, and whether the drop triangle is drawn.
    #[allow(clippy::too_many_arguments)]
    fn dot(
        &self,
        b: &ModelBoundary,
        starts: bool,
        before: Option<&Permission>,
        continues: bool,
        reassigned: bool,
        joined_own: bool,
        leaves_undivided: bool,
    ) -> (Vec<&'static str>, Vec<String>, bool) {
        use crate::facts::table::{Init, Why};
        use crate::svg_generator::hover_messages as hm;

        let name = self.rap.name();
        let n = styled_name_html(name);
        let res = noun(self.rap);
        let mut events = Vec::new();
        let mut lines = Vec::new();
        let mut draw_drop = false;

        let before_obs = self.cell_before_at(&b.leg, b.row);
        let after_obs = self.cell_after_at(&b.leg, b.row);
        let before_cell = before_obs.and_then(|o| o.cell.ok());
        let after_cell = after_obs.and_then(|o| o.cell.ok());

        // A reference's last use (D9: its liveness ends with no fact of its
        // own on the place) on the row a loan made in this body is released
        // from it: its borrow ends here, where its line ends. (Not where it
        // is passed on, copied, moved or returned: the loan lives on in the
        // copy, or in the caller.)
        let passed_on = self.arrows_at(b.row).any(|a| matches!(a,
            Arrow::Copy { from, .. } | Arrow::Move { from, .. } | Arrow::Return { from, .. } if from == name));
        if b.effects.is_empty() && b.attachment == Some(crate::facts::draw_model::Attachment::LivenessEnd) && self.rap.is_ref() && !passed_on
            && self.arrows_at(b.row).any(|a| matches!(a, Arrow::Release { holder: Some(h), loan, .. } if h == name && self.body.loan_kinds.contains_key(loan)))
        {
            let kinds = self.released_kinds(b.row, name, false);
            let mutable = if kinds.len() == 1 { kinds.contains(&true) } else { matches!(self.rap, ResourceAccessPoint::MutRef(_)) };
            events.push(if mutable { "mutable_die" } else { "static_die" });
            lines.push(if mutable { hm::event_dot_mut_return(name) } else { hm::event_dot_static_return(name) });
        }

        match b.structure {
            "fork" => {
                events.push("branch");
                lines.push(format!("{n} has a separate timeline path for each branch of this conditional"));
            }
            "join" => {
                events.push("branch_join");
                let perm = b.branch.as_ref().and_then(|key| self.place.plan.branches.get(key)?.join_cell.as_ref());
                let join_info = b.branch.as_ref().and_then(|key| {
                        let branch = *self.body.branch_hirs.get(key)?;
                        let jc = self.table.join_cell(self.body.function.body, branch, self.rap)?;
                        Some((&jc.cell, Some(jc)))
                    })
                    // (A join that changes a place the branch doesn't
                    // divide, with no join snapshot: the cell it observes.)
                    .or_else(|| b.changed.then(|| b.point.and_then(|p| resolve_cell(self.table, self.body.function, self.column_key(), CellRef::Point(p)))
                        .and_then(|o| o.cell.ok()).or(after_cell)).flatten().map(|cell| (cell, None)));
                // (A loop's head the body goes round to with the value moved
                // out, `draw_model`'s loop-head merge.)
                let text = if b.changed && b.branch.is_none() && b.looped.is_some() {
                    hm::event_dot_loop_head_maybe_moved(name)
                } else if let Some((cell, jc)) = join_info {
                    if self.rap.is_ref() {
                        if cell.init == Init::Own && cell.reference_live() == Some(false) {
                            format!("{}. Its reference slot is still initialized.", hm::event_dot_branch_merge_borrow_ended(name))
                        } else if cell.init == Init::Own && !cell.holds.is_empty() && !self.rap.is_mutref()
                            && before.is_some_and(has_value)
                        {
                            hm::event_dot_unchanged_shared_reference(name)
                        } else if cell.init == Init::Own {
                            hm::event_dot_branch_merge_unchanged(name)
                        } else if cell.init == Init::Unassigned {
                            hm::event_dot_branch_merge_still_unassigned(name, &[])
                        } else if cell.init == Init::Maybe {
                            hm::state_maybe_init(name, cell)
                        } else {
                            hm::event_dot_branch_merge_conditional_ends()
                        }
                    } else if cell.init == Init::Own && !titles::has_partial_move(cell) {
                        if before.is_some_and(has_value) {
                            hm::event_dot_branch_merge_unchanged(name)
                        } else if self.rap.is_copy_owner() || self.rap.is_plain_value() {
                            hm::event_dot_branch_merge_bound_copy(name, &[], false)
                        } else {
                            hm::event_dot_branch_merge_bound(name, &[], false)
                        }
                    } else if cell.init == Init::Maybe
                        && cell.cause == Some("moved")
                        && before.is_some_and(has_value)
                        && perm.is_some_and(|p| p.init == "maybe")
                        && !self.place.legs.values().flatten().any(|iv| iv.from == b.row && iv.to > b.row && iv.state.init == "own")
                    {
                        hm::event_dot_branch_merge_move(
                            name, self.rap.drops_nothing(), self.rap.is_mut(), &self.rap.drop_note(), None, Some(cell),
                        )
                    } else if cell.init == Init::Maybe && (cell.cause == Some("unassigned") || b.changed) {
                        hm::state_maybe_init(name, cell)
                    } else if cell.init == Init::Unassigned {
                        hm::event_dot_branch_merge_still_unassigned(name, &[])
                    } else if cell.init == Init::Partly || titles::has_partial_move(cell) {
                        titles::partly_moved_cell_title(
                            self.rap, self.table, self.body.function, b.row, cell,
                            &|f| jc.and_then(|jc| self.table.join_field_cell(self.body.function, jc, f)),
                        )
                        // (At a merge the model adds, a part with no name of
                        // its own, an enum's payload, may be moved out.)
                        .unwrap_or_else(|| if b.changed && b.branch.is_none() { hm::state_unnamed_part(name, true) }
                            else { hm::event_dot_branch_merge_conditional_ends() })
                    } else {
                        hm::event_dot_branch_merge_conditional_ends()
                    }
                } else if joined_own {
                    hm::event_dot_branch_merge_unchanged(name)
                } else {
                    hm::event_dot_branch_merge_conditional_ends()
                };
                lines.push(text);
            }
            // A loop's closing brace, where the place's line goes round
            // again, or (in a loop nothing breaks out of) runs on: the code
            // after the loop never runs, so nothing is dropped here (#1057).
            // A call that never returns, where the place's line ends: the
            // code after it never runs, and whether anything is dropped
            // depends on how the call leaves (a panic unwinds and drops it).
            "never_returns" => if let Some(call) = &b.call {
                events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });
                let call = styled_name_html(call);
                lines.push(if self.rap.is_ref() || self.rap.drops_nothing() {
                    format!("{call} doesn't return here, so the code after it never runs. {n} holds no resource to drop")
                } else {
                    format!("{call} doesn't return here, so the code after it never runs. If it panics, {n}'s {res} is dropped as the panic unwinds; if it never ends or ends the program, it is never dropped")
                });
            }
            // Where a loop's exits meet and the place holds its value on
            // every one of them (`draw_model`'s loop exit).
            "loop_exit" => if let Some(lp) = b.looped {
                events.push("loop_exit_kept");
                // (A recorded note for this exit, which knows whether every
                // `break` comes after a new value, says it instead.)
                let noted = self.annotations(b.row, AnnKind::Note).iter().any(|a| a.ingredients.iter()
                    .any(|i| matches!(i, Ingredient::NoteEvent(ev) if matches!(**ev, ExternalEvent::LoopExitKept { .. }))));
                let way = if lp.bare { "the code after the loop is reached only through a `break`, and it holds one at every `break`" }
                    else { "it holds one on every way out of the loop" };
                if !noted {
                    lines.push(if self.rap.is_ref() { format!("{n} holds a reference here: {way}") }
                        else if lp.bare { hm::event_dot_loop_exit_kept(name, false, self.rap.holds_value()) }
                        else { format!("{n} owns a {res} here: it owns one on every way out of the loop") });
                }
            }
            "loop_end" => if let Some(lp) = b.looped {
                if lp.ends {
                    events.push("loop_end");
                    let what = if self.rap.is_ref() { "reference" } else { res };
                    lines.push(format!("{n} still holds its {what} where the loop goes back to its start"));
                } else {
                    use crate::svg_generator::data::LoopExits;
                    events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });
                    let owns = !self.rap.is_ref() && !self.rap.drops_nothing();
                    let moved = self.place.boundaries.iter().any(|o| o.row >= lp.head && o.row <= lp.end && o.effects.contains(&Fx::Move));
                    lines.push(hm::event_dot_loop_runs_on(name, owns, if lp.returns { LoopExits::Dropping } else { LoopExits::Other }, moved));
                }
            }
            _ => {}
        }

        let is_projected_move_arrow = |a: &Arrow| -> bool {
            self.body.model.arrow_records.iter().any(|r| {
                r.arrow == *a && r.projected && r.place_label.as_deref().is_some_and(|l| l != name.as_str())
            })
        };
        let mine = |a: &&Arrow| match a {
            Arrow::Move { from, .. } if from == name && !is_projected_move_arrow(a) => true,
            Arrow::Copy { from, .. } | Arrow::Return { from, .. } if from == name => true,
            _ => false,
        };
        let deref_write_here = self.arrows_at(b.row).any(|a| matches!(a,
            Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to == &format!("*{name}")))
            || self.body.deref_writes.contains(&(name.clone(), b.row))
                && self.table.is_box(self.body.function, name)
                && before.is_some_and(has_value)
                && !self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to == name));
        let proj_moves = self.projected_moves_at(b.row, after_cell);
        let has_whole_move_out = self.arrows_at(b.row).any(|a| mine(&a))
            || before.is_some_and(has_value) && after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Moved { .. })));
        let has_move_out = has_whole_move_out || !proj_moves.is_empty();
        let assigned_here = after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Assigned { .. })))
            || self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to == name));
        let gains_value = self.place.legs.iter()
            .filter(|(l, _)| **l == b.leg || l.is_empty() || b.leg.starts_with(&format!("{l}/")))
            .any(|(_, ivs)| ivs.iter().any(|iv| iv.from == b.row && iv.to > b.row && has_value(&iv.state)));
        // Never turn a move out (whole or projected: `*b`, `arr[0]`, `(opt as Some).0`)
        // into an acquisition of ownership! Only treat `Fx::Move` as `Fx::Init` when
        // there is no outgoing move and the place actually received a value here.
        let moved_in = !has_move_out && !deref_write_here
            && ((!before.is_some_and(has_value) && (gains_value || leaves_undivided))
                || assigned_here);

        // A scope end on the row of an exit the leg goes on past (the model
        // puts a returning arm the place isn't divided at on the leg it
        // leaves): the place's scope can't end on the path that goes on,
        // so it ends on the exit's path (D10).
        let exit_scope_end = continues && !b.effects.is_empty()
            && b.effects.iter().all(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead))
            && self.place.boundaries.iter().any(|o| o.leg == b.leg && o.row == b.row && o.structure == "fn_exit");
        let leaves_undivided = leaves_undivided || exit_scope_end;
        let exit_cond = leaves_undivided.then(|| match self.body.exits.get(&b.row).map(Vec::as_slice) {
            Some([exit]) => Some(exit.condition(b.row)),
            _ => None,
        }).flatten();
        let reassigned_val = (reassigned || gains_value && before.is_some_and(has_value)
            || after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Assigned { reassign: true, .. }))))
            && exit_cond.is_none();
        let moved_here = (b.effects.contains(&Fx::Move) && !moved_in && has_whole_move_out)
            || has_whole_move_out
            || (b.effects.contains(&Fx::Move) && !moved_in && proj_moves.is_empty())
            || ((before.is_some_and(has_value) || has_whole_move_out)
                && self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Move))
                && proj_moves.is_empty() && !moved_in);
        let effects = b.effects.iter().filter(|e| !(**e == Fx::Move && moved_in && b.effects.contains(&Fx::Init)))
            .map(|e| if *e == Fx::Move && moved_in { &Fx::Init } else { e });

        for effect in effects {
            match effect {
                // D13: a value the desugaring hands over (the loop's next
                // item, a closure call's result) is stated as the written
                // construct's.
                Fx::Init if matches!(self.init_protocol(b.row), Some(Protocol::ForLoop | Protocol::Call)) => {
                    events.push("acquire");
                    lines.push(match self.init_protocol(b.row) {
                        Some(Protocol::ForLoop) => format!("Each pass of the `for` loop gives {n} the iterator's next item"),
                        _ => format!("{n} is given the value the closure call returns"),
                    });
                }
                Fx::Init if b.structure == "fn_entry" => {
                    events.push("init_ref_param");
                    lines.push(if self.rap.is_ref() {
                        hm::event_dot_ref_init_from_caller(name, self.rap.is_mutref())
                    } else if self.rap.is_copy_owner() {
                        hm::event_dot_copy_init_from_caller(name)
                    } else if self.rap.is_plain_value() {
                        hm::event_dot_owner_init_from_caller_value(name)
                    } else {
                        hm::event_dot_owner_init_from_caller(name)
                    });
                }
                Fx::Init if b.structure == "fn_entry_field" => {
                    events.push("acquire");
                    let param = self.body.model.params.get(name);
                    lines.push(if self.rap.is_ref() {
                        hm::event_dot_ref_init_from_caller(name, self.rap.is_mutref())
                    } else if let Some(part) = param.filter(|p| !p.whole && !p.copy) {
                        hm::event_dot_param_part_moved_in(name, &part.arg)
                    } else if param.is_some_and(|p| p.copy) {
                        hm::event_dot_copy_init_from_caller(name)
                    } else {
                        // No argument classification: retain only the known origin.
                        format!("{n} comes from the caller")
                    });
                }
                Fx::Init if self.rap.is_closure() => {
                    events.push("acquire");
                    let mut captures: Vec<(String, &'static str)> = Vec::new();
                    for a in self.arrows_at(b.row) {
                        let cap = match a {
                            Arrow::Move { from, to, .. } if to == name => shown(from).map(|f| (f, "moved")),
                            Arrow::Copy { from, to, .. } if to == name => shown(from).map(|f| (f, "copied")),
                            Arrow::Borrow { lender, holder, kind, .. } if holder == name => {
                                let how = match *kind {
                                    "mut" => "mutably borrowed",
                                    "unique" => "uniquely borrowed",
                                    _ => "immutably borrowed",
                                };
                                shown(lender).map(|f| (f, how))
                            }
                            _ => None,
                        };
                        if let Some(c) = cap {
                            if !captures.contains(&c) { captures.push(c); }
                        }
                    }
                    lines.push(hm::event_dot_closure_bind_with_captures(name, &captures));
                }
                Fx::Init if self.rap.is_ref() => {
                    events.push("acquire");
                    if !b.effects.contains(&Fx::Borrow) && (!reassigned_val || !before.is_some_and(has_value)) {
                        let pointee_value = self.rap.points_to_copy();
                        lines.push(if self.rap.is_mutref() {
                            hm::event_dot_mut_borrow(name, pointee_value)
                        } else {
                            hm::event_dot_static_borrow(name, pointee_value)
                        });
                    }
                }
                Fx::Init if self.rap.holds_borrow() && after_cell.is_some_and(|c| !c.holds.is_empty() || !c.borrowed_from.is_empty()) => {
                    events.push("acquire");
                    let from_loans: Vec<usize> = after_cell
                        .map(|c| c.holds.iter().copied().chain(c.borrowed_from.iter().copied()).collect())
                        .unwrap_or_default();
                    let mut described = false;
                    if let Some(loan) = from_loans.first().and_then(|&id| self.table.loan(self.body.function, id)) {
                        if let Some(lender) = shown(&loan.lender) {
                            let how = if loan.kind == "mut" { "mutably" } else { "immutably" };
                            lines.push(format!("{n} holds a {res} that {how} borrows {}'s resource ({n} isn't a reference itself)", styled_name_html(&lender)));
                            described = true;
                        }
                    }
                    if !described {
                        lines.push(if self.rap.is_plain_value() {
                            hm::event_dot_acquire_value(name)
                        } else if self.rap.is_copy_owner() {
                            hm::event_dot_acquire_copyable(name)
                        } else {
                            hm::event_dot_acquire(name)
                        });
                    }
                }
                Fx::Init if self.rap.is_copy_owner() || self.rap.is_plain_value() => {
                    events.push("acquire");
                    let from = self.arrows_at(b.row).find_map(|a| match a {
                        Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } if to == name => {
                            let f = shown(from)?;
                            self.body.model.places.contains_key(&f).then_some(f)
                        }
                        _ => None,
                    });
                    if reassigned_val && before.is_some_and(has_value) {
                        lines.push(match from {
                            Some(f) if self.rap.is_copy_owner() => hm::event_dot_copyable_assign_copy(name, &f),
                            _ => hm::event_dot_copyable_assign(name),
                        });
                    } else if self.rap.is_plain_value() {
                        lines.push(hm::event_dot_acquire_value(name));
                    } else {
                        lines.push(hm::event_dot_acquire_copyable(name));
                    }
                }
                Fx::Init if deref_write_here => {
                    events.push("acquire");
                    let star = format!("*{name}");
                    let maybe = before_cell.and_then(|c| {
                        let p = c.parts.as_ref()?;
                        if p.moved.contains(&star) {
                            None
                        } else if p.maybe.contains(&star) {
                            Some((false, true))
                        } else {
                            None
                        }
                    });
                    let was_empty = before_cell.is_some_and(|c| {
                        c.parts.as_ref().is_some_and(|p| p.moved.contains(&star) || p.maybe.contains(&star))
                    });
                    if was_empty {
                        lines.push(hm::event_dot_box_contents_write_after_move(&star, None, maybe));
                    } else {
                        lines.push(format!("The old value at {} is dropped and the replacement is stored there", styled_name_html(&star)));
                    }
                }
                Fx::Init => {
                    events.push("acquire");
                    lines.push(hm::event_dot_acquire(name));
                }
                Fx::Move => {
                    events.push(if exit_cond.is_some() { "exit_path_move" } else { "move" });
                    if !proj_moves.is_empty() && !has_whole_move_out {
                        for (field, dest) in &proj_moves {
                            let f_html = styled_name_html(field);
                            let line = match dest.as_deref() {
                                Some("drop") | Some("std::mem::drop") => hm::event_dot_move_to_drop(field, &"drop".to_owned(), false, ""),
                                Some("<return>") => format!("{f_html}'s resource is moved to the caller"),
                                _ => format!("{f_html}'s resource is moved"),
                            };
                            lines.push(line);
                        }
                    } else {
                        let to = self.arrows_at(b.row).filter(mine).find_map(|a| match a {
                            Arrow::Return { .. } => Some("<return>".to_owned()),
                            Arrow::Move { to, .. } => shown(to),
                            _ => None,
                        }).or_else(|| after_cell.and_then(|c| c.why.iter().find_map(|w| match w {
                            Why::Moved { to } if !to.is_empty() => Some(to.clone()),
                            _ => None,
                        }))).or_else(|| self.macro_or_callee(b.row, AnnKind::Move).map(|(c, _)| c));
                        let folded = to.as_deref().and_then(|to| protocol(self.body, b.row, to))
                            .filter(|p| *p != Protocol::Deref);
                        // (T2: a payload moved out of the place, `(opt as Some).0`,
                        // and where it went.)
                        let partial_move = (!has_whole_move_out).then(|| self.body.model.arrow_records.iter().find_map(|r| match &r.arrow {
                            Arrow::Move { from, to, row } if r.projected && *row == b.row && from == name => Some(shown(to)),
                            _ => None,
                        })).flatten();
                        let via = to.as_deref().map(|to| format!(" ({})", styled_name_html(to))).unwrap_or_default();
                        let to_caller = to.as_deref() == Some("<return>") || to.as_deref() == Some("the caller");
                        lines.push(match (to.as_deref(), folded) {
                            (_, Some(Protocol::ForLoop)) => format!("{n}'s {res} is moved into the `for` loop's iterator{via}"),
                            (_, Some(Protocol::Try)) => format!("{n}'s {res} is moved into the `?` operator{via}"),
                            (_, Some(Protocol::Call)) => format!("{n} is moved into the call {}{via}: a closure called by value (`FnOnce`) is used up by the call", styled_name_html(&format!("{name}()"))),
                            (_, Some(Protocol::Index)) => format!("{n}'s {res} is moved into the indexing{via}"),
                            (_, Some(Protocol::Deref)) => unreachable!("filtered above"),
                            _ if self.rap.is_ref() => hm::event_dot_ref_moved(name, to_caller, self.rap.points_to_copy(), self.rap.is_mutref()),
                            (Some("drop") | Some("std::mem::drop"), None) => hm::event_dot_move_to_drop(name, &"drop".to_owned(), self.rap.holds_value(), &self.rap.drop_note()),
                            (_, None) if !to_caller && partial_move.is_some() => match partial_move.flatten() {
                                Some(to) => format!("Move from the value inside {n} to {}", styled_name_html(&to)),
                                None => format!("Part of {n}'s {res} is moved out"),
                            },
                            (_, None) if to_caller => format!("{n}'s {res} is moved to the caller"),
                            _ => hm::event_dot_move_to(name, self.rap.holds_value()),
                        });
                    }
                }
                Fx::Copy => {
                    let is_proj_of = |label: &str| {
                        label == format!("*{name}")
                            || label.starts_with(&format!("{name}["))
                            || label.starts_with(&format!("{name}."))
                    };
                    let proj_copy_label = self.body.model.arrow_records.iter().find_map(|r| {
                        if arrow_row(&r.arrow) != b.row { return None; }
                        let (Arrow::Copy { ref from, .. } | Arrow::Return { ref from, .. }) = r.arrow else { return None };
                        if let Some(l) = r.place_label.as_deref().filter(|l| is_proj_of(l)) {
                            return Some(l.to_owned());
                        }
                        if is_proj_of(from) { return Some(from.clone()); }
                        None
                    });
                    let deref_copy = before.is_some_and(has_value) && proj_copy_label.is_some();
                    let source = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Copy { from, .. } | Arrow::Return { from, .. } if from == name));
                    let incoming_copy = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Copy { to, .. } if to == name))
                        || after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Assigned { .. })))
                        || !before.is_some_and(has_value);
                    let to_caller = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Return { from, .. } if from == name));
                    if source || deref_copy {
                        events.push("duplicate");
                        if let Some(label) = proj_copy_label.filter(|_| deref_copy) {
                            lines.push(format!("{}'s value is copied", styled_name_html(&label)));
                        } else if self.rap.is_ref() && to_caller {
                            lines.push(hm::event_dot_copy_ref_to_caller(name));
                        } else if self.rap.is_ref() {
                            lines.push(hm::event_dot_ref_copied(name, self.rap.points_to_copy()));
                        } else if to_caller {
                            lines.push(hm::event_dot_copy_to_caller(name));
                        } else {
                            lines.push(hm::event_dot_copy_to(name));
                        }
                    } else if incoming_copy {
                        events.push("copy");
                        let from = self.arrows_at(b.row).find_map(|a| match a {
                            Arrow::Copy { from, to, .. } if to == name => {
                                let f = shown(from)?;
                                self.body.model.places.contains_key(&f).then_some(f)
                            }
                            _ => None,
                        });
                        if reassigned_val && before.is_some_and(has_value) {
                            lines.push(match from {
                                Some(f) => hm::event_dot_copyable_assign_copy(name, &f),
                                None => hm::event_dot_copyable_assign(name),
                            });
                        } else {
                            lines.push(hm::event_dot_acquire_copyable(name));
                        }
                    }
                }
                Fx::Borrow => {
                    let mut lends: Vec<(String, &'static str, bool)> = Vec::new();
                    for a in self.arrows_at(b.row) {
                        if let Arrow::Borrow { lender, holder, kind, .. } = a {
                            if shown(lender).as_deref() == Some(name.as_str()) {
                                let mutable = *kind == "mut";
                                let through = lender.starts_with('*')
                                    || self.body.model.arrow_records.iter().any(|r| {
                                        r.arrow == *a && r.place_label.as_deref().is_some_and(|l| l.starts_with('*'))
                                    })
                                    || self.rap.is_ref() && after_cell.is_some_and(|c| c.lent.iter().any(|l| {
                                        self.table.loan(self.body.function, l.loan)
                                            .is_some_and(|info| info.through.as_deref() == Some(name.as_str()))
                                    }))
                                    || self.rap.is_ref() && self.annotations(b.row, AnnKind::Lend { mutable })
                                        .iter().flat_map(|ann| &ann.ingredients).any(|i| matches!(i,
                                            Ingredient::Implicit(crate::svg_generator::data::ImplicitRef::Receiver { .. }
                                                | crate::svg_generator::data::ImplicitRef::FormatArg { .. })));
                                if !lends.iter().any(|(_, k, t)| k == kind && *t == through) {
                                    lends.push((holder.clone(), *kind, through));
                                }
                            }
                        }
                    }
                    if lends.is_empty() {
                        for a in self.arrows_at(b.row) {
                            if let Arrow::Return { from, .. } = a {
                                if shown(from).as_deref() == Some(name.as_str()) {
                                    if let Some((kind, through)) = self.body.model.arrow_records.iter()
                                        .find(|r| r.arrow == *a && matches!(r.transfer, "shared" | "mut"))
                                        .map(|r| (r.transfer, r.place_label.as_deref().is_some_and(|l| l.starts_with('*'))))
                                    {
                                        // (A reference returned out of what a non-reference
                                        // holds, `xs[0]` of `[&i32; 2]`, borrows that referent,
                                        // not this place.)
                                        if !lends.iter().any(|(_, k, _)| *k == kind) && (self.rap.is_ref() || !through) {
                                            lends.push(("the caller".to_owned(), kind, through));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    // D1: a loan into an arm's value whose destination gets it
                    // only at the join (the model's `staged_branch_result` record).
                    let staged_branch_result = |a: &Arrow| self.body.model.arrow_records.iter().find(|r| r.arrow == *a && r.staged_branch_result);
                    // (Every arm's lender, when the arms share the row: `(if c
                    // { &x } else { &s }, 1)`.)
                    let mut staged: Vec<String> = Vec::new();
                    for a in self.arrows_at(b.row) {
                        if let (Arrow::Borrow { holder, lender, .. }, Some(r)) = (a, staged_branch_result(a)) {
                            let label = r.place_label.clone().filter(|_| r.projected).unwrap_or_else(|| lender.clone());
                            if holder == name && !staged.contains(&label) { staged.push(label); }
                        }
                    }
                    // (A reborrow through this place that the place doesn't
                    // receive, `*s` returned as `s`'s holder when s isn't
                    // assigned on the row, isn't a loan it holds.)
                    let receives = assigned_here || self.place.boundaries.iter().any(|o| o.row == b.row && o.effects.contains(&Fx::Init));
                    let hold = self.arrows_at(b.row).find_map(|a| match a {
                        Arrow::Borrow { holder, lender, kind, .. } if holder == name
                            && (receives || shown(lender).as_deref() != Some(name.as_str())) =>
                            Some((*kind, staged_branch_result(a).map(|_| staged.clone()))),
                        _ => None,
                    });
                    for (holder, kind, through) in lends.iter().cloned() {
                        let mutable = kind == "mut";
                        events.push(if mutable { "mutable_lend" } else { "static_lend" });
                        if self.arrows_at(b.row).any(|a| matches!(a, Arrow::Borrow { lender, holder: h, kind: k, .. }
                            if shown(lender).as_deref() == Some(name.as_str()) && *h == holder && *k == kind) && staged_branch_result(a).is_some())
                        {
                            lines.push(hm::event_dot_lend_to_branch_value(name, &holder, mutable, self.rap.holds_value(), self.rap.is_ref()));
                            continue;
                        }
                        let macro_by = self.macro_or_callee(b.row, AnnKind::Lend { mutable }).filter(|(c, _)| c.ends_with('!'));
                        if let Some(p) = protocol(self.body, b.row, &holder).filter(|p| macro_by.is_none() && *p != Protocol::Deref) {
                            let how = if mutable { "mutably" } else { "immutably" };
                            let via = format!(" ({})", styled_name_html(holder.trim_end_matches("()")));
                            let what = match p {
                                Protocol::ForLoop => format!("the `for` loop's iterator{via}"),
                                Protocol::Call => format!("the call {}{via}", styled_name_html(&format!("{name}()"))),
                                Protocol::Try => format!("the `?` operator{via}"),
                                Protocol::Index => format!("the indexing{via}"),
                                Protocol::Deref => unreachable!("filtered above"),
                            };
                            lines.push(if mutable { format!("{n}'s {res} is {how} borrowed by {what}; {n} can't be used while the borrow is live") }
                                else { format!("{n}'s {res} is {how} borrowed by {what}; {n} is read-only while the borrow is live") });
                            continue;
                        }
                        let by = self.macro_or_callee(b.row, AnnKind::Lend { mutable }).map(|(c, _)| c)
                            .or_else(|| shown(&holder)).unwrap_or_else(|| "a reference".to_owned());
                        if self.rap.is_ref() {
                            if through {
                                lines.push(hm::event_dot_lend_through_ref(name, &by, mutable, self.rap.is_mutref(), self.rap.points_to_copy()));
                            } else if mutable {
                                lines.push(hm::event_dot_mut_lend_ref_var(name, &by));
                            } else {
                                lines.push(hm::event_dot_static_lend_ref_var(name, &by));
                            }
                        } else {
                            lines.push(if mutable {
                                hm::event_dot_mut_lend(name, &by, self.rap.holds_value())
                            } else {
                                hm::event_dot_static_lend(name, &by, self.rap.may_have_interior_mut(), self.rap.holds_value())
                            });
                        }
                        for ann in self.annotations(b.row, AnnKind::Lend { mutable }) {
                            let callee = ann.ingredients.iter().find_map(|i| match i {
                                Ingredient::Macro(m) => Some(m.clone()),
                                Ingredient::Callee(c) => Some(c.clone()),
                                _ => None,
                            });
                            for ing in &ann.ingredients {
                                if let Ingredient::Implicit(imp) = ing {
                                    match imp {
                                        crate::svg_generator::data::ImplicitRef::FormatArg { .. } => {
                                            if let Some(m) = &callee {
                                                lines.push(format!("{} borrows {n} for formatting through an implicit shared reference, so {n} isn't moved", styled_name_html(m)));
                                            }
                                        }
                                        crate::svg_generator::data::ImplicitRef::Receiver { .. } => {
                                            if let Some(c) = &callee {
                                                let how = if mutable { "mutable" } else { "shared" };
                                                lines.push(format!("{n} is passed to {} by {how} reference (as self, implicitly borrowed)", styled_name_html(c)));
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    if let Some((kind, staged)) = hold {
                        let mutable = kind == "mut";
                        events.push(if mutable { "mutable_borrow" } else { "static_borrow" });
                        let pointee_value = self.rap.points_to_copy();
                        lines.push(if let Some(lenders) = staged {
                            hm::event_dot_branch_value_borrows(name, &lenders, mutable)
                        } else if mutable {
                            hm::event_dot_mut_borrow(name, pointee_value)
                        } else {
                            hm::event_dot_static_borrow(name, pointee_value)
                        });
                    } else if lends.is_empty() && before.is_some_and(has_value) {
                        let exclusive = after_cell.is_some_and(|c| c.lent.iter().any(|l| matches!(l.kind, "mut" | "unique")));
                        let is_part = after_cell.is_some_and(|c| {
                            !c.lent.is_empty() && c.lent.iter().all(|l| {
                                self.table.loan(self.body.function, l.loan)
                                    .is_some_and(|info| info.part_of.contains(name) && !info.whole.contains(name))
                            })
                        });
                        events.push(if exclusive { "mutable_lend" } else { "static_lend" });
                        if is_part {
                            lines.push(if exclusive {
                                format!("Part of {n} is mutably borrowed here")
                            } else {
                                format!("Part of {n} is borrowed here")
                            });
                        } else if let Some((callee, _)) = self.macro_or_callee(b.row, AnnKind::Lend { mutable: exclusive }) {
                            if self.rap.is_ref() {
                                lines.push(if exclusive {
                                    hm::event_dot_mut_lend_ref_var(name, &callee)
                                } else {
                                    hm::event_dot_static_lend_ref_var(name, &callee)
                                });
                            } else if exclusive {
                                lines.push(hm::event_dot_mut_lend(name, &callee, self.rap.holds_value()));
                            } else {
                                lines.push(hm::event_dot_static_lend(name, &callee, self.rap.may_have_interior_mut(), self.rap.holds_value()));
                            }
                        } else {
                            lines.push(format!("{n} is borrowed here"));
                        }
                    }
                }
                Fx::BorrowEnd | Fx::HoldEnd => {
                    let holder_side = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Release { holder: Some(h), .. } if h == name));
                    let lender_side = self.arrows_at(b.row).any(|a| matches!(a,
                        Arrow::Release { lender: Some(Lender::Column(l) | Lender::Deref(l)), .. } if l == name));
                    let holder_live = before.is_some_and(has_value);
                    // (With no release arrow on the row, a lender's kinds are
                    // those of the loans of it the boundary's facts end.)
                    let ended_kinds = |kinds: BTreeSet<bool>, lender: bool| if kinds.is_empty() && lender {
                        b.loans.iter().filter(|l| self.table.loan(self.body.function, **l).is_some_and(|info| info.lender == *name))
                            .filter_map(|l| self.body.loan_kinds.get(l).copied()).collect()
                    } else { kinds };
                    if holder_live && (holder_side || !lender_side && self.rap.is_ref()) {
                        let kinds = ended_kinds(self.released_kinds(b.row, name, false), false);
                        let mutable = if kinds.len() == 1 {
                            kinds.contains(&true)
                        } else {
                            matches!(self.rap, ResourceAccessPoint::MutRef(_))
                        };
                        events.push(if mutable { "mutable_die" } else { "static_die" });
                        if *effect == Fx::HoldEnd && !holder_side && !mutable && self.rap.is_ref() {
                            // P5: if the lender still has a live loan through another holder,
                            // state that this reference stops using its shared reference while
                            // the borrow of the lender remains live.
                            let continuing = before_cell.and_then(|c| {
                                let &loan_id = c.holds.first()?;
                                let info = self.table.loan(self.body.function, loan_id)?;
                                let lender_still_lent = after_obs
                                    .and_then(|o| o.related(&info.lender))
                                    .is_some_and(|lc| !lc.lent.is_empty());
                                lender_still_lent.then(|| (info.lender.clone(), info.kind))
                            });
                            if let Some((lender, kind)) = continuing {
                                lines.push(hm::reference_hold_end(name, &lender, kind));
                            } else {
                                lines.push(format!("{n} stops using its shared reference."));
                            }
                        } else {
                            lines.push(if mutable { hm::event_dot_mut_return(name) } else { hm::event_dot_static_return(name) });
                        }
                    }
                    if lender_side || !holder_side && !self.rap.is_ref() {
                        let kinds = ended_kinds(self.released_kinds(b.row, name, true), true);
                        let mutable = if kinds.len() == 1 { kinds.contains(&true) } else { before.is_some_and(|p| p.mutable) };
                        events.push(if mutable { "mutable_reacquire" } else { "static_reacquire" });
                        let dead_holder = self.arrows_at(b.row).find_map(|a| match a {
                            Arrow::Release { holder: Some(h), lender: Some(Lender::Column(l) | Lender::Deref(l)), loan, .. }
                                if l == name && !holder_live_at(self.body, h, b.row)
                                    && !self.arrows_at(b.row).any(|a| matches!(a, Arrow::Borrow { lender: ln, holder: hh, .. } if hh == h && shown(ln).as_deref() == Some(name.as_str()))) => Some((h.clone(), *loan)),
                            _ => None,
                        });
                        if self.rap.is_ref() {
                            let release_info = self.arrows_at(b.row).find_map(|a| match a {
                                Arrow::Release { holder, lender: Some(kind), loan, .. } if matches!(kind, Lender::Column(l) | Lender::Deref(l) if l == name) => {
                                    let is_deref = matches!(kind, Lender::Deref(_))
                                        || self.table.loan(self.body.function, *loan).is_some_and(|i| i.through.is_some());
                                    Some((holder.as_deref().and_then(shown), is_deref))
                                }
                                _ => None,
                            });
                            let (mut borrower, mut is_deref) = release_info.unwrap_or((None, false));
                            let still_lent = after_cell.is_some_and(|c| !c.lent.is_empty());
                            if borrower.is_none() && !still_lent {
                                borrower = self.macro_or_callee(b.row, AnnKind::Lend { mutable }).map(|(c, _)| c)
                                    .or_else(|| self.arrows_at(b.row).find_map(|a| match a {
                                        Arrow::Borrow { lender, holder, .. } if shown(lender).as_deref() == Some(name.as_str()) => shown(holder),
                                        _ => None,
                                    }));
                                if borrower.is_some() && self.annotations(b.row, AnnKind::Lend { mutable })
                                    .iter().flat_map(|ann| &ann.ingredients).any(|i| matches!(i,
                                        Ingredient::Implicit(crate::svg_generator::data::ImplicitRef::Receiver { .. }
                                            | crate::svg_generator::data::ImplicitRef::FormatArg { .. })))
                                {
                                    is_deref = true;
                                }
                            }
                            if is_deref {
                                lines.push(hm::event_dot_reacquire_through_ref(name, borrower.as_ref(), mutable, self.rap.is_mutref(), self.rap.points_to_copy()));
                            } else if mutable {
                                lines.push(hm::event_dot_mut_reacquire_ref_var(name));
                            } else {
                                lines.push(hm::event_dot_static_reacquire_ref_var(name));
                            }
                        } else {
                            lines.push(if mutable { hm::event_dot_mut_reacquire(name, self.rap.holds_value()) }
                                else { hm::event_dot_static_reacquire(name, self.rap.holds_value()) });
                        }
                        let lent_at = |h: &str| self.body.model.arrows.iter().filter_map(|a| match a {
                            Arrow::Borrow { lender, holder, row, .. } if lender == name && holder == h && *row <= b.row => Some(*row),
                            _ => None,
                        }).max();
                        if let Some((h, loan_id)) = dead_holder {
                            if let Some(last) = holder_last_use(self.body, &h, b.row) {
                                lines.push(format!("{n} is no longer borrowed: the borrow ended here (its holder {} was last used at L{last})", styled_name_html(&h)));
                            } else if let Some(lent) = lent_at(&h) {
                                lines.push(format!("{n} is no longer borrowed: the borrow ended here (it was lent to {} at L{lent})", styled_name_html(&h)));
                            } else if let Some(line) = self.table.loan_line(self.body.function, loan_id) {
                                lines.push(format!("{n} is no longer borrowed: the borrow from L{line} ended here"));
                            }
                        }
                    }
                }
                Fx::Repoint => { events.push("acquire"); lines.push(format!("{n} is given another reference")); }
                Fx::Drop if !reassigned_val || moved_here || deref_write_here || !before.is_some_and(has_value) || events.contains(&"move") => {}
                Fx::Drop if self.rap.is_ref() => {
                    // A reference never owns a resource; a drop on a reference column
                    // with a deref write (`*r = ...`) drops and replaces the pointee.
                    if self.body.deref_writes.contains(&(name.clone(), b.row)) {
                        events.push("write_through_ref");
                        lines.push(hm::event_dot_write_through_deref(name, &format!("*{name}"), self.rap.points_to_copy()));
                    }
                }
                Fx::Drop => {
                    let is_box = self.table.is_box(self.body.function, name);
                    let box_deref_overwrite = is_box
                        && !b.effects.contains(&Fx::Init)
                        && !self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { to, .. } if to == name))
                        && proj_moves.is_empty();
                    let moved_star_here = proj_moves.iter().any(|(f, _)| f == &format!("*{name}"));
                    if box_deref_overwrite {
                        events.push("owner_drop_at_reassign");
                        let star = format!("*{name}");
                        lines.push(format!("The old value at {} is dropped and the replacement is stored there", styled_name_html(&star)));
                        if before.is_some_and(|p| p.init == "own" && !p.partial) {
                            draw_drop = true;
                        }
                    } else if moved_star_here {
                        // `b = Box::new(*b)`: `*b` moved out on this row; only the Box shell is freed.
                        lines.push(hm::event_dot_owner_drop_at_reassign_box_contents_moved(name));
                    } else {
                        events.push("owner_drop_at_reassign");
                        let local = self.place.locals.iter().copied().next().filter(|_| self.place.locals.len() == 1)
                            .or_else(|| self.rap.owner_local());
                        let how = self.table.reassignment_drop(self.body.function, name, b.row, local);
                        let box_emptied = before_cell.is_some_and(|c| {
                            c.parts.as_ref().is_some_and(|p| p.moved.contains(&format!("*{name}")))
                        });
                        let partly = before_cell.is_some_and(|c| c.init == Init::Partly || titles::has_partial_move(c));
                        let can_draw_drop = before.is_some_and(|p| p.init == "own" && !p.partial);
                        if box_emptied {
                            lines.push(hm::event_dot_owner_drop_at_reassign_box_contents_moved(name));
                            if can_draw_drop { draw_drop = true; }
                        } else if partly || how == Some("drops_rest") {
                            let flag = if before_cell.is_some_and(|c| c.may) {
                                " A runtime drop flag tracks which parts still need to be dropped."
                            } else { "" };
                            lines.push(format!("{n} acquires ownership of a new resource. Rust drops the initialized parts of its previous value.{flag}"));
                            if can_draw_drop { draw_drop = true; }
                        } else if how == Some("drops_if_init") || before.is_some_and(|p| p.init == "maybe") {
                            lines.push(hm::event_dot_owner_drop_at_reassign_maybe_moved(name, &self.rap.drop_note(), false));
                            if can_draw_drop { draw_drop = true; }
                        } else if how != Some("nothing_to_drop") {
                            lines.push(hm::event_dot_owner_drop_at_reassign(name, &self.rap.drop_note()));
                            if can_draw_drop { draw_drop = true; }
                        }
                    }
                }
                Fx::ScopeEnd | Fx::StorageDead => {}
                Fx::TempDrop => { events.push("temporary_drop"); lines.push("The temporary value is dropped here".to_owned()); }
            }
        }

        let early_exit = continues && (b.structure == "fn_exit" || b.effects.contains(&Fx::ScopeEnd))
            && !b.effects.contains(&Fx::StorageDead)
            || leaves_undivided;
        // A `break` or `continue` out of a loop or block the place isn't
        // declared in ends the leg's path, not the place's scope: the place
        // lives on where the loop or block goes on.
        let breaks_past_decl = b.route.as_ref().is_some_and(|r| r.outlived);
        let path_end_only = b.structure == "fn_exit" && b.effects.is_empty() && breaks_past_decl;
        let ends = !early_exit && !path_end_only && (b.structure == "fn_exit" || b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead))
            || b.effects.contains(&Fx::Drop) && !reassigned_val);
        if ends && !events.iter().any(|e| *e == "owner_drop_at_reassign") {
            let had_own_whole = before.is_some_and(|p| p.init == "own" && !p.partial) || before.is_none() && starts;
            let dropped_fact = b.effects.contains(&Fx::Drop) && !moved_here;
            let local = self.place.locals.iter().copied().next().filter(|_| self.place.locals.len() == 1)
                .or_else(|| self.rap.owner_local());
            let needs_drop = !self.rap.is_ref() && !self.rap.holds_value();
            events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });

            let init_here = b.effects.contains(&Fx::Init) || events.iter().any(|e| matches!(*e, "acquire" | "init_ref_param"));
            let can_draw_drop = before.is_some_and(|p| p.init == "own" && !p.partial)
                || before.is_none() && starts && init_here && proj_moves.is_empty();
            if self.rap.is_static() {
                lines.push(hm::event_dot_static(name));
            } else if self.rap.is_ref() {
                lines.push(hm::event_dot_ref_go_out_of_scope(name));
            } else if self.rap.is_closure() {
                let captures = self.table.closure_captures(self.body.function, name).unwrap_or(0);
                if captures > 0 && dropped_fact && before.is_some_and(|p| p.init == "maybe") {
                    lines.push(hm::event_dot_closure_go_out_of_scope_maybe_moved(name, captures, false, true));
                    if can_draw_drop { draw_drop = true; }
                } else if captures > 0 && dropped_fact && (had_own_whole || init_here && proj_moves.is_empty()) {
                    lines.push(hm::event_dot_closure_go_out_of_scope(name, captures));
                    if can_draw_drop { draw_drop = true; }
                } else if captures > 0 && (moved_here || before.is_some_and(|p| p.init == "moved")) {
                    lines.push(format!("{}. No resource is dropped.", hm::event_dot_owner_go_out_of_scope(name)));
                } else {
                    lines.push(hm::event_dot_owner_go_out_of_scope(name));
                }
            } else if let Some(split) = local.and_then(|l| self.table.partial_drop(self.body.function, name, b.row, l, None)) {
                lines.push(hm::event_dot_partial_scope_drop(
                    name, split, self.rap.drops_nothing(), self.table.is_box(self.body.function, name),
                ));
                if split.drops_resource && dropped_fact && can_draw_drop {
                    draw_drop = true;
                }
            } else if before_cell.is_some_and(|c| c.parts.as_ref().is_some_and(|p| p.moved.contains(&format!("*{name}"))))
                || proj_moves.iter().any(|(f, _)| f == &format!("*{name}"))
            {
                lines.push(hm::event_dot_box_contents_moved_go_out_of_scope(name, true));
                if dropped_fact && can_draw_drop { draw_drop = true; }
            } else if dropped_fact && before.is_some_and(|p| p.init == "maybe") {
                if before_cell.is_some_and(|c| c.cause == Some("unassigned")) {
                    lines.push(hm::event_dot_go_out_of_scope_maybe_init(name, &self.rap.drop_note(), false));
                } else {
                    lines.push(hm::event_dot_go_out_of_scope_maybe_moved(name, &self.rap.drop_note(), false));
                }
                // Only set the drop triangle when a stroke reaches this dot or the wording
                // names a runtime drop flag (matching `drop-without-value`'s rule).
                if can_draw_drop { draw_drop = true; }
            } else if dropped_fact && (had_own_whole || init_here && proj_moves.is_empty()) {
                let base = hm::event_dot_owner_go_out_of_scope(name);
                if self.rap.holds_borrow() {
                    lines.push(format!("{base}{}", hm::event_dot_holder_drop_suffix()));
                } else {
                    lines.push(format!("{base}{}", hm::event_dot_resource_dropped_suffix(&self.rap.drop_note())));
                }
                if can_draw_drop { draw_drop = true; }
            } else {
                let base = hm::event_dot_owner_go_out_of_scope(name);
                if needs_drop && !init_here && before_cell.is_some_and(|c| c.init == Init::Unassigned) {
                    lines.push(format!("{base}. No resource is dropped: {n} was never assigned a value."));
                } else if needs_drop && (moved_here || before.is_some_and(|p| p.init == "moved")) {
                    lines.push(format!("{base}. No resource is dropped."));
                } else {
                    lines.push(base);
                }
            }
        }
        // Render any `Note` annotations recorded for this place on `b.row`
        // (`TiedParamNote`, `ReslicedInPlace`, `DeadElseNote`, `DeadLoanNote`,
        // `ChainFail*`, `LoopMaybeInit`, `LoopExitKept`).
        for ann in self.annotations(b.row, AnnKind::Note) {
            for ing in &ann.ingredients {
                if let Ingredient::NoteEvent(ev) = ing {
                    if let Some(text) = note_annotation_text(ev) {
                        if !lines.contains(&text) {
                            lines.push(text);
                        }
                    }
                }
            }
        }
        if let Some(to) = self.part_moved_out(b) {
            events.push("move");
            lines.push(match to {
                Some(to) => format!("Part of {n}'s {res} is moved to {}", styled_name_html(&to)),
                None => format!("Part of {n}'s {res} is moved out"),
            });
        }
        if b.selection == Selection::Unexplained && b.effects.is_empty() {
            events.push("unexplained");
            lines.push(format!("{n}'s access changes here"));
        }
        if let Some(cond) = &exit_cond {
            for line in &mut lines {
                let lower = line.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    .then(|| line[..1].to_ascii_lowercase() + &line[1..]);
                *line = format!("{cond}, {}", lower.unwrap_or_else(|| line.clone()));
            }
            if b.effects.contains(&Fx::Drop) && !moved_here && before.is_some_and(|p| p.init == "own" && !p.partial) {
                let part_moved = self.body.model.places.iter().any(|(other, place)| other.starts_with(&format!("{name}."))
                    && place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Move)));
                events.push("exit_path_drop");
                // (a drop that runs on that path: its triangle, as for any drop)
                draw_drop = true;
                lines.push(if part_moved { format!("{cond}, the rest of {n} is dropped here") }
                    else { format!("{cond}, {n}'s {res} is dropped here") });
            } else if b.effects.contains(&Fx::Drop) && !moved_here && before.is_some_and(|p| p.init == "maybe") {
                // (moved out above on some paths only: a drop flag decides)
                events.push("exit_path_drop");
                lines.push(format!("{cond}, {n} goes out of scope here. Its {res} is dropped only if it wasn't moved out above (a drop flag decides)"));
            } else if b.effects.contains(&Fx::Drop) && !moved_here && before.is_some_and(|p| p.init == "moved") {
                events.push("exit_path_scope_end");
                lines.push(format!("{cond}, {n} goes out of scope here. No {res} is dropped: it was moved out above"));
            } else if before.is_some_and(|p| p.init != "unassigned") && (b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead)) && !b.effects.contains(&Fx::Drop)
                // (or the exit itself, where it leaves the place's scope: a
                // `return`, or a `break` out of the loop it is declared in;
                // a drop on the same path states it already, unless the
                // value was moved out there first)
                || b.structure == "fn_exit" && b.effects.is_empty() && !breaks_past_decl && {
                    let here = |fx: Fx| self.place.boundaries.iter().any(|o| o.leg == b.leg && o.row == b.row && o.effects.contains(&fx));
                    !here(Fx::Drop) || here(Fx::Move)
                }) {
                // (no destructor runs: the scope end alone, D9; not for a
                // binding the exit leaves before it gets a value, `let x =
                // f()?;`)
                events.push("exit_path_scope_end");
                lines.push(format!("{cond}, {n} goes out of scope here"));
            }
        }
        // A reference's last use (D9) that nothing else on the row states:
        // its line ends here, where rustc's liveness ends its use. What it
        // borrows stays borrowed as long as the borrow checker says (a
        // caller's loan, until the call returns), and no destructor runs.
        if events.is_empty() && b.effects.is_empty() && b.attachment == Some(crate::facts::draw_model::Attachment::LivenessEnd)
            && self.rap.is_ref()
        {
            events.push("ref_last_use");
            lines.push(format!("The reference {n} holds is not used after this point"));
        }
        (events, lines, draw_drop)
    }
}

fn arrow_row(arrow: &Arrow) -> usize {
    match arrow {
        Arrow::Move { row, .. } | Arrow::Copy { row, .. } | Arrow::Borrow { row, .. } | Arrow::Release { row, .. } | Arrow::Return { row, .. } => *row,
    }
}

/// Each column's room left and right of its line, in branch-weight
/// units (`layout::extent` of its place's lane tree), for
/// `compute_column_layout`: the tree `LaneAnchors` places the lanes with,
/// so the reserved width and the drawn lanes can't drift.
pub(super) fn column_extents(vd: &VisualizationData) -> BTreeMap<u64, (i64, i64)> {
    BODIES.with(|cell| {
        let bodies = cell.borrow();
        vd.timelines.iter().filter(|(_, t)| !t.resource_access_point.is_fn()).filter_map(|(&hash, t)| {
            let start = vd.fn_source_lines.get(&hash)?;
            let body = bodies.iter().find(|b| b.function.body == start.body)?;
            let (place, _) = body.model.column_place(t.resource_access_point.name(), vd.row_layout.column_locals.get(&hash), vd.row_layout.synthetic_places.get(&hash))?;
            Some((hash, layout::extent(&lane_tree(&place.plan.branches, ""))))
        }).collect()
    })
}

/// Renders every column from its model. Returns `(lowest painted y, updated width)`.
pub(super) fn render(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
) -> (i64, i32) {
    BODIES.with(|cell| render_with(&cell.borrow(), output, vd, layout, registry, width))
}

fn render_with(
    bodies: &[SingleBody],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
) -> (i64, i32) {
    // Source line -> display row (the first row showing it).
    let body_cols = BodyColumns::from_registration(vd);
    let mut display: BTreeMap<usize, usize> = BTreeMap::new();
    for (row, line) in vd.row_lines.iter().enumerate() {
        if let Some(line) = line { display.entry(*line).or_insert(row); }
    }
    let y_of = |line: usize| display.get(&line).map(|&row| (row, get_y_axis_pos(row)));
    let mut bottom = 0i64;
    // Every dot drawn, by (function line, column) and y: arrows end on
    // dots (an arrow endpoint is a boundary of its place).
    let mut col_dots: BTreeMap<(rustc_hir::def_id::DefIndex, String, i64), Vec<i64>> = BTreeMap::new();
    let mut dot_ys: BTreeMap<(rustc_hir::def_id::DefIndex, String, i64, i64), i64> = BTreeMap::new();
    let mut col_lanes: BTreeMap<u64, BTreeSet<i64>> = BTreeMap::new();
    let mut dot_points: Vec<(i64, i64)> = Vec::new();
    let mut pending_dots: Vec<SingleDot> = Vec::new();
    // The column strokes drawn (centre lines), for the arrow pass's
    // clearance: slanted legs and vertical stretches.
    let mut strokes: Vec<((f64, f64), (f64, f64))> = Vec::new();
    // `fn_start_lines` are rows after the layout's inserted blank rows;
    // the models know source lines.
    let source_line = |row: usize| vd.row_lines.get(row).copied().flatten().unwrap_or(row);
    // Column x by (body, name), for arrows (the body by its compiler id:
    // two functions can start on one line).
    let mut columns: BTreeMap<(rustc_hir::def_id::DefIndex, String), (u64, f64)> = BTreeMap::new();
    for (&hash, timeline) in &vd.timelines {
        if timeline.resource_access_point.is_fn() { continue; }
        let (Some(data), Some(start)) = (layout.get(&hash), vd.fn_source_lines.get(&hash)) else { continue };
        columns.insert((start.body.index, timeline.resource_access_point.name().clone()), (hash, data.x_val as f64));
    }
    for (&hash, timeline) in &vd.timelines {
        let rap = &timeline.resource_access_point;
        if rap.is_fn() { continue; }
        let (Some(data), Some(&fn_row), Some(start)) = (layout.get(&hash), vd.fn_start_lines.get(&hash), vd.fn_source_lines.get(&hash)) else { continue };
        let fn_line = source_line(fn_row);
        let debug = std::env::var_os("RV3_SINGLE_DEBUG").is_some();
        let Some(body) = bodies.iter().find(|b| b.function.body == start.body) else {
            if debug { eprintln!("RV3_SINGLE_DEBUG no body for {} at fn line {fn_line}; bodies {:?}", rap.name(), bodies.iter().map(|b| b.fn_line).collect::<Vec<_>>()); }
            continue;
        };
        // The column's place: the one registration binds it to, by its MIR
        // locals or compiler temporary (same-name bindings are separate
        // places unless one column draws them, D10's precondition).
        let bound = body.model.column_place(rap.name(), vd.row_layout.column_locals.get(&hash), vd.row_layout.synthetic_places.get(&hash));
        if std::env::var_os("RV3_PLAN_CENSUS").is_some() {
            // (The column's binding, and what its plan leaves open.)
            let cause = match (vd.row_layout.synthetic_places.get(&hash), vd.row_layout.column_locals.get(&hash)) {
                (Some(_), _) => "a temporary the model doesn't track",
                (None, Some(_)) => "locals the facts give no column of this name",
                (None, None) => "no compiler local (a parameter or temporary label, a static the facts don't name)",
            };
            match bound {
                Some((place, binding)) => {
                    eprintln!("RV3_PLAN\tbinding\t{binding:?}\t{}", rap.name());
                    for (class, why, at) in crate::facts::draw_model::plan_gaps(place) { eprintln!("RV3_PLAN\t{class}\t{why}\t{}\t{at}", rap.name()); }
                    for (key, b) in &place.plan.branches { eprintln!("RV3_PLAN\tfork\t{}\t{}\t{key}", b.why, rap.name()); }
                }
                None => eprintln!("RV3_PLAN\tidentity\t{cause}\t{}", rap.name()),
            }
        }
        let Some((place, _)) = bound else {
            if debug { eprintln!("RV3_SINGLE_DEBUG no place {} in fn line {fn_line}; places {:?}", rap.name(), body.model.places.keys().collect::<Vec<_>>()); }
            continue;
        };
        if std::env::var("RV3_SINGLE_DUMP").is_ok_and(|n| n == "*" || n == *rap.name()) {
            eprintln!("RV3_SINGLE_DUMP {} fn {fn_line} branches {:?} loops {:?}\n{}", rap.name(), body.branches, body.loop_heads,
                serde_json::to_string(place).unwrap_or_default());
        }
        let ctx = Ctx { body, table: &vd.state_table, rap, place };
        let x0 = data.x_val as f64;
        // This place's branches and lanes: the model's plan decides which
        // branches divide it and which leg owns each row of each lane, in
        // which state (D11, `draw_model::plan_branches`, `lane_plan`); the
        // renderer doesn't rank them.
        let plan = &place.plan.branches;
        let forked: BTreeSet<&String> = plan.iter().filter(|(_, b)| b.forks).map(|(key, _)| key).collect();
        // (A place given its value in the arms, `deferred`; an arm whose
        // path leaves the branch, `leaving_arm`.)
        let deferred = |key: &String| plan.get(key).is_some_and(|b| b.deferred);
        let leaving_arm = |key: &String, i: usize| plan.get(key).is_some_and(|b| b.arms.iter().any(|a| a.index == i && !a.leaves.is_empty()));
        // The lane a leg's mark at a row is drawn on (`draw_model::lane_of`).
        let lane_at = |leg: &str, row: usize| lane_of(plan, leg, row, true);
        // Every lane's x and every fork, join and column end, from one
        // branch tree (the one `column_extents` reserved the width with).
        let anchors = LaneAnchors::new(plan, x0, &|row| y_of(row).map(|(_, y)| y));
        col_lanes.entry(hash).or_default().extend(anchors.x.values().map(|x| *x as i64));
        // Dots: every boundary the selection rule draws, and the
        // structural ones, merged per (lane, row). A fork or join dot sits
        // on the lane its branch leaves, at the branch's anchor.
        let mut at: BTreeMap<(String, usize), DotEntry> = BTreeMap::new();
        for b in &place.boundaries {
            if !b.selection.is_dot() && !matches!(b.structure, "fork" | "join" | "fn_entry" | "fn_entry_field" | "fn_exit" | "cleanup" | "loop_end" | "loop_exit" | "never_returns") { continue; }
            // A join no arm reaches, that leaves the place no value: every
            // arm's lane ended inside the branch (moved in each arm), and no
            // arm's edge into the join holds a value (nor is an arm with no
            // rows of its own drawn inactive up to it); nothing meets there.
            if b.structure == "join" && !b.changed && b.branch.as_ref().and_then(|key| Some((key, plan.get(key)?))).is_some_and(|(key, pb)|
                !pb.join_cell.as_ref().is_some_and(Permission::has_value) && pb.join.is_some_and(|j| pb.arms.iter().all(|a| {
                    let lane = arm_lane(pb.lane.as_deref().unwrap_or(""), key, a.index);
                    a.exit.as_ref().is_some_and(|e| !e.has_value()) && (a.rows.is_some() || !pb.fork_cell.as_ref().is_some_and(Permission::has_value))
                        && !place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.to >= j))
                }))) { continue; }
            // The model can name one path with its arms in either order
            // ("65.0/58.1", "58.1/65.0"): read the boundary's path from both.
            let canon = |l: &str| { let mut c: Vec<String> = l.split('/').filter(|c| !c.is_empty()).map(str::to_owned).collect(); c.sort_unstable(); c };
            let path: Vec<&Interval<Permission>> = place.legs.iter().filter(|(l, _)| canon(l) == canon(&b.leg)).flat_map(|(_, ivs)| ivs).collect();
            let starts = path.iter().any(|iv| iv.from == b.row && has_value(&iv.state));
            // Before the row: on the boundary's path, else (an arm that
            // starts on this row) on the legs it branches from.
            let enclosing: Vec<&Interval<Permission>> = place.legs.iter()
                .filter(|(l, _)| { let c = canon(l); c.len() < canon(&b.leg).len() && c.iter().all(|x| canon(&b.leg).contains(x)) })
                .flat_map(|(_, ivs)| ivs).collect();
            let before = path.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| iv.from)
                .or_else(|| enclosing.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| (iv.from, iv.to)))
                // A place given its value on an earlier row and first
                // observed on this one (a parameter's last use on the row
                // after its signature): it enters the row in the row's
                // first observed state, before the row's effects. (Only on
                // a leg drawn as itself: an undivided arm's point is one
                // path's, not the drawn line's.)
                .or_else(|| (lane_at(&b.leg, b.row) == b.leg && place.boundaries.iter().any(|o| o.row < b.row && o.effects.contains(&Fx::Init)
                        && canon(&o.leg).iter().all(|x| canon(&b.leg).contains(x)))
                    ).then(|| path.iter().find(|iv| iv.from == b.row)).flatten())
                .map(|iv| &iv.state);
            // The place keeps a value on this leg past the row (a point
            // observed after it), not just at the row itself.
            // (A scope end or drop no stroke of its lane arrives at, after
            // the path ran on a deeper leg the boundary's leg doesn't name
            // (an arm the place isn't divided at): the place's state before
            // it is the table's cell right before the boundary's statement,
            // when that holds no value. Not at a reassignment.)
            let lane = lane_at(&b.leg, b.row);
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
            // A boundary on an arm the place isn't divided at, drawn on the
            // lane the branch leaves: when that arm leaves (a `break`, a
            // `return`) and the lane keeps a value past the row on another
            // leg, the arm's scope end is the leaving path's, not the
            // drawn line's.
            // (Or a boundary on the leg itself at a written exit: a loop's
            // returning arm the model counts as the leg it leaves going on,
            // `return i;` inside a `for`, whose path ends there by its route.)
            let written_exit = place.boundaries.iter().any(|o| o.leg == b.leg && o.row == b.row && o.structure == "fn_exit"
                && o.route.as_ref().is_some_and(|r| r.kind.is_some()));
            let lane = lane_at(&b.leg, b.row);
            let leaves_undivided = (lane != b.leg || written_exit) && !continues
                && place.boundaries.iter().any(|o| o.leg == b.leg && o.row == b.row && o.structure == "fn_exit")
                && place.legs.iter().any(|(l, ivs)| *l != b.leg && lane_at(l, b.row) == lane
                    && ivs.iter().any(|iv| has_value(&iv.state) && iv.to > b.row));
            // A drop is a reassignment's only where a new value arrives on
            // the same row; otherwise drop elaboration put it at the end
            // of the place's scope.
            // (A value that arrives and leaves on one row, a one-line match
            // arm's binding, is a life of its own, not a reassignment: the
            // place held nothing before the row.)
            let reassigned = before.is_some_and(has_value) && place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Init))
                // or the place still holds a value past the row on this path
                // or a leg it lies on (`v = (v.1, v.0)`): not its scope's end
                // (the plan's cover: a leg the place's own fork divides
                // doesn't own the arms' rows)
                || place.plan.cover.iter().filter(|c| { let (l, own) = (canon(&c.leg), canon(&b.leg));
                        l.iter().all(|x| own.contains(x)) || own.iter().all(|x| l.contains(x)) })
                    .any(|c| c.from <= b.row && c.to > b.row && has_value(&c.state));
            let joined_own = b.structure == "join" && b.branch.as_ref().and_then(|key| plan.get(key)?.join_cell.as_ref())
                .is_some_and(|p| p.init == "own" && !p.partial);
            let (mut events, lines, draw_drop) = ctx.dot(b, starts, before, continues, reassigned, joined_own, leaves_undivided);
            // (A reference's last use is a dot only where its line ends on
            // its lane: where the lane's line goes on past the row, the use
            // ends on another path, an arm the place isn't divided at.)
            if events == ["ref_last_use"] && place.plan.lanes.get(&lane_at(&b.leg, b.row))
                .is_some_and(|l| l.spans.iter().any(|sp| sp.from <= b.row && sp.to > b.row)) { events.clear(); }
            if events.is_empty() { continue; }
            let (lane, mark) = if matches!(b.structure, "fork" | "join") {
                // The lane its own branch leaves (the boundary names the
                // branch: two can fork or join on one row).
                match b.branch.as_ref().filter(|key| forked.contains(key)).and_then(|key| Some((key, plan.get(key)?.lane.clone()?))) {
                    Some((key, lane)) => (lane, Some((b.structure == "join", key.clone()))),
                    // (A join that changes a place the branch doesn't
                    // divide: a dot on the lane it is on.)
                    None if b.structure == "join" && b.changed => (lane, None),
                    None => continue,
                }
            } else { (lane, None) };
            let entry = at.entry((lane, b.row)).or_default();
            for e in events { if !entry.events.contains(&e) { entry.events.push(e); } }
            for l in lines { if !entry.lines.contains(&l) { entry.lines.push(l); } }
            entry.drop |= draw_drop;
            if entry.mark.is_none() { entry.mark = mark; }
        }
        // An arm whose place's scope ends on its branch's join row (a
        // binding a let-chain's condition makes, dropped as the arm or the
        // failed condition leaves): its lane ends at that dot, with no
        // slant to the join. A join every arm's lane ends before, or at
        // such a dot, joins nothing: no join dot either.
        let ends_at = |at: &BTreeMap<(String, usize), DotEntry>, lane: &str, row: usize| at.get(&(lane.to_owned(), row))
            .is_some_and(|e| e.events.iter().any(|ev| matches!(*ev, "owner_go_out_of_scope" | "ref_go_out_of_scope")));
        let empty_joins: Vec<(String, usize)> = at.iter().filter(|(_, e)| e.events == ["branch_join"])
            .filter_map(|((lane, row), e)| {
                let key = e.mark.as_ref().filter(|(join, _)| *join)?.1.clone();
                let pb = plan.get(&key)?;
                let reaches = pb.arms.iter().any(|a| {
                    let arm = arm_lane(pb.lane.as_deref().unwrap_or(""), &key, a.index);
                    place.plan.lanes.get(&arm).is_some_and(|l| l.spans.iter().any(|sp| sp.to >= *row)) && !ends_at(&at, &arm, *row)
                });
                let all_end = pb.arms.iter().any(|a| ends_at(&at, &arm_lane(pb.lane.as_deref().unwrap_or(""), &key, a.index), *row));
                (!reaches && all_end && !pb.join_cell.as_ref().is_some_and(has_value)).then(|| (lane.clone(), *row))
            }).collect();
        for k in empty_joins { at.remove(&k); }
        // A reference written through (`*slot = &ALT;`, MIR's deref write)
        // whose dot states nothing else: the write, not a new loan.
        if rap.is_ref() {
            for ((_, row), entry) in at.iter_mut() {
                if entry.lines.is_empty() && entry.events.contains(&"acquire") && body.deref_writes.contains(&(rap.name().clone(), *row)) {
                    entry.lines.push(crate::svg_generator::hover_messages::event_dot_write_through_deref(
                        rap.name(), &format!("*{}", rap.name()), rap.points_to_copy()));
                }
            }
        }
        // The join of a branch whose arms give the place its value: where
        // the lanes meet, the place holds the value the arm that ran gave
        // it (the model has no join boundary for a place it doesn't divide).
        for key in forked.iter().filter(|key| !place.arm_forks.contains(&body.branches[**key].1) && deferred(key)) {
            let Some(join) = body.branches[*key].1 else { continue };
            let leaves = plan.get(*key).and_then(|b| b.lane.clone()).unwrap_or_default();
            let arms: BTreeSet<usize> = place.legs.keys().flat_map(|leg| leg_arms(leg)).filter(|(b, _)| b == *key).map(|(_, i)| i).collect();
            let diverged: Vec<(String, Vec<crate::svg_generator::data::BranchExit>)> = arms.iter().filter(|i| leaving_arm(key, **i)).map(|i| {
                use crate::svg_generator::data::BranchExit;
                let label = body.arm_labels.get(*key).and_then(|l| l.get(*i)).cloned().unwrap_or_default();
                let rows = place.boundaries.iter().filter(|b| b.structure == "fn_exit" && leg_arms(&b.leg).last() == Some(&((*key).clone(), *i))).map(|b| b.row);
                let mut how: Vec<BranchExit> = rows.flat_map(|row| body.exits.get(&row).cloned().unwrap_or_default()).map(|e| match e {
                    Exit::Return | Exit::Try => BranchExit::Return,
                    Exit::BreakLoop => BranchExit::Break,
                    Exit::BreakBlock => BranchExit::BreakBlock,
                    Exit::Continue => BranchExit::Continue,
                }).collect();
                how.dedup();
                if how.is_empty() { how.push(BranchExit::Other); }
                (label, how)
            }).collect();
            let name = rap.name();
            let line = if rap.is_ref() { crate::svg_generator::hover_messages::event_dot_branch_merge_bound_ref(name, rap.is_mutref(), &diverged, false) }
                else if rap.never_drops() || rap.is_plain_value() { crate::svg_generator::hover_messages::event_dot_branch_merge_bound_copy(name, &diverged, false) }
                else { crate::svg_generator::hover_messages::event_dot_branch_merge_bound(name, &diverged, false) };
            let entry = at.entry((leaves, join)).or_default();
            if !entry.events.contains(&"branch_join") { entry.events.push("branch_join"); }
            if !entry.lines.contains(&line) { entry.lines.push(line); }
            if entry.mark.is_none() { entry.mark = Some((true, (*key).clone())); }
        }
        // A mark's y: a fork or join dot at its branch's anchor, any other
        // on its lane's column. A stroke leaving a join of a branch that
        // leaves its lane starts at that join, and one reaching such a
        // branch's fork ends at the fork.
        let dot_y = |lane: &str, row_y: i64, mark: &Option<(bool, String)>| match mark {
            Some((true, key)) => anchors.join.get(key).copied().unwrap_or(row_y),
            Some((false, key)) => anchors.fork.get(key).copied().unwrap_or(row_y),
            None => anchors.on_lane(lane, row_y),
        };
        let stroke_end_y = |lane: &str, row: usize, row_y: i64, start: bool| -> i64 {
            let branch = dividing(plan, lane).into_iter().find(|(_, b)| if start { b.join == Some(row) } else { b.fork == Some(row) });
            match (branch, at.get(&(lane.to_owned(), row))) {
                (Some((key, _)), _) => (if start { anchors.join.get(key) } else { anchors.fork.get(key) }).copied().unwrap_or(row_y),
                (None, Some(entry)) => dot_y(lane, row_y, &entry.mark),
                (None, None) => anchors.on_lane(lane, row_y),
            }
        };
        let lane_of_cell = |leg: &str, row: usize| lane_at(leg, row);
        // Strokes: each lane's runs of rows (`lane_plan`), each in its
        // resolved state, drawn between two marks of the lane (its dots,
        // and for an arm the fork it leaves and the join it reaches, drawn
        // as the slanted ends, and the forks and joins of the branches
        // that leave it); a run before the first mark or after the last
        // is left undrawn.
        let mut trunk_runs: Vec<(usize, i64, usize, i64, State)> = Vec::new();
        // The rows each lane's strokes cover, for the inactive arm
        // segments below.
        let mut drawn_spans: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        for (lane, lane_plan) in &place.plan.lanes {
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
            let (Some(&first), Some(&last)) = (marks.first(), marks.last()) else { continue };
            let parent = lane_plan.parent.clone().unwrap_or_default();
            let parent_x = anchors.x_of(&parent);
            let label = arm.and_then(|(a, _)| body.arm_labels.get(&a.branch)?.get(a.index).cloned());
            // (Strokes are also cut where an interval of a leg drawn on the
            // lane starts or ends, as each observation's stretch.)
            // (And at the join of a branch the lane's legs pass, where the
            // join cell is observed.)
            let seams: BTreeSet<usize> = place.legs.iter().flat_map(|(leg, ivs)| ivs.iter().flat_map(|iv| [iv.from, iv.to])
                .filter(move |&r| lane_at(leg, r) == *lane))
                .chain(plan.values().filter_map(|b| b.join.filter(|&j| lane_at(&b.parent, j) == *lane)))
                // (and where the place's live state on the lane changes, D11)
                .chain(place.live.iter().filter(|(r, live)| lane_at(&live.leg, **r) == *lane
                    && place.live.get(&(**r - 1)).is_some_and(|prev| prev.state != live.state)).map(|(r, _)| *r)).collect();
            for span in &lane_plan.spans {
                let (from, to) = (span.from.max(first), span.to.min(last));
                if from >= to { continue; }
                let mut cuts: Vec<usize> = vec![from, to];
                cuts.extend(marks.iter().chain(&seams).copied().filter(|&m| m > from && m < to));
                cuts.sort_unstable();
                cuts.dedup();
                for piece in cuts.windows(2) {
                    let (p, q) = (piece[0], piece[1]);
                    // A line doesn't go on from a dot that ends its scope
                    // (unless the same dot gives it a new value).
                    if at.get(&(lane.clone(), p)).is_some_and(|e| e.events.iter().any(|e| e.ends_with("go_out_of_scope"))
                        && !e.events.iter().any(|e| matches!(*e, "acquire" | "copy" | "init_ref_param"))) { continue; }
                    // (A dot that gives the place its value starts the line.)
                    let gives_value = at.get(&(lane.clone(), p)).is_some_and(|e|
                        e.events.iter().any(|e| matches!(*e, "acquire" | "copy" | "init_ref_param")));
                    let entering = span.arrival == Arrival::Fork && p == span.from;
                    let state = &span.state;
                    let (Some((r1, row_y1)), Some((r2, row_y2))) = (y_of(p), y_of(q)) else { continue };
                    // An arm's ends at its fork and join are slanted back to
                    // the lane it leaves.
                    let from_fork = arm.is_some() && fork == Some(p);
                    // (An arm whose path leaves the branch never reaches the join.)
                    let to_join = arm.is_some_and(|(a, b)| b.arms.iter().any(|pa| pa.index == a.index && !pa.leaves_branch())) && join == Some(q);
                    let key = arm.map(|(a, _)| a.branch.clone()).unwrap_or_default();
                    let y1 = if from_fork { anchors.fork.get(&key).copied().unwrap_or(row_y1) } else { stroke_end_y(lane, p, row_y1, true) };
                    let y2 = if to_join { anchors.join.get(&key).copied().unwrap_or(row_y2) } else { stroke_end_y(lane, q, row_y2, false) };
                    if y2 <= y1 { continue; }
                    bottom = bottom.max(y2);
                    let shown_state = state_of(rap, state);
                    let kind = if lane.is_empty() { rv_attrs::LINE } else { rv_attrs::BRANCH_LINE };
                    // An arm's stroke is a branch line's `line` part, as the
                    // default draws it (the checks read arms by it).
                    // (Only where the stroke is one `<line>` carrying the
                    // attributes; a hollow or lent stroke's are on its group.)
                    let rv_in = |shown: &State, part: Option<&'static str>| {
                        let rv = Rv::new(kind).state(shown).var(rap.name()).rows(r1, r2);
                        match part { Some(part) => rv.part(part).attrs(), None => rv.attrs() }
                    };
                    // The slants into and out of an arm's column end at its
                    // column's top and bottom; the column runs straight
                    // between them (and through each row's middle).
                    let mut parts: Vec<(f64, i64, f64, i64, String, Permission)> = Vec::new();
                    let mut top = y1;
                    let seg_title = || stroke_title(body, vd, &body_cols, place, rap, lane, p, state, &shown_state, &lane_of_cell, entering, gives_value);
                    if from_fork {
                        let title = label.as_deref().map_or_else(&seg_title, crate::svg_generator::hover_messages::state_arm_split);
                        top = anchors.top.get(lane).copied().unwrap_or(y1 + SLANT).clamp(y1, y2);
                        parts.push((parent_x, y1, x, top, title, state.clone()));
                    }
                    let bottom_y = if to_join { anchors.bottom.get(lane).copied().unwrap_or(y2 - SLANT).clamp(top, y2) } else { y2 };
                    if bottom_y > top { parts.push((x, top, x, bottom_y, seg_title(), state.clone())); }
                    // An arm's dot on its join row sits where the slant to
                    // the join starts: the slant shows the state that dot
                    // leaves, and there is none where it leaves no value
                    // (a one-line `else { take(s); }` moves s there).
                    let left = at.contains_key(&(lane.clone(), q)).then(|| place.legs.get(&span.leg)
                            .and_then(|ivs| ivs.iter().filter(|iv| iv.from == q).last()))
                        .flatten().map(|iv| iv.state.clone());
                    if to_join && left.as_ref().is_none_or(has_value) && !ends_at(&at, lane, q) {
                        let out = left.filter(has_value).unwrap_or_else(|| state.clone());
                        let out_title = || if out == *state { seg_title() } else {
                            stroke_title(body, vd, &body_cols, place, rap, lane, q, &out, &state_of(rap, &out), &lane_of_cell, false, false)
                        };
                        let title = match label.as_deref() {
                            // (with the state the dot left, where it changed)
                            Some(label) if out != *state => format!("{} {}", crate::svg_generator::hover_messages::state_arm_join(label), out_title()),
                            Some(label) => crate::svg_generator::hover_messages::state_arm_join(label),
                            None => out_title(),
                        };
                        parts.push((x, bottom_y, parent_x, y2, title, out));
                    }
                    for (x1, y1, x2, y2, title, part_state) in parts {
                        let shown_part = state_of(rap, &part_state);
                        strokes.push(((x1, y1 as f64), (x2, y2 as f64)));
                        let mut line = VerticalLineData {
                            line_class: String::new(), hash, x1, x2, y1, y2,
                            title, opacity: 1.0, dasharray: "none".to_owned(),
                            rv: format!(" data-rv-leg=\"{lane}\"{}", rv_in(&shown_part, None)),
                        };
                        if lane.is_empty() {
                            append_line(&shown_part, &mut line, rap, data, output, registry);
                        } else {
                            append_arm_line(&shown_part, &mut line, rap, data, output, registry, lane, &|part| rv_in(&shown_part, part));
                        }
                    }
                    drawn_spans.entry(lane.clone()).or_default().push((p, q));
                    if lane.is_empty() && rap.is_ref() {
                        trunk_runs.push((r1, y1, r2, y2, shown_state.clone()));
                    }
                }
            }
        }
        // An arm with a dot on its fork row (a loan that ends on the switch
        // edge, ArmEntry) is entered in the branch's fork cell: the slant from
        // the fork to the top of the arm's lane, where that dot sits, when
        // the arm's own strokes don't start there.
        let mut entry_slants: BTreeSet<String> = BTreeSet::new();
        for (lane, row) in at.keys() {
            let Some(lane_plan) = place.plan.lanes.get(lane) else { continue };
            let Some(arm) = &lane_plan.arm else { continue };
            let Some(branch) = plan.get(&arm.branch) else { continue };
            if branch.fork != Some(*row) || drawn_spans.get(lane).is_some_and(|spans| spans.iter().any(|&(p, _)| p == *row)) { continue; }
            let Some(entry) = branch.fork_cell.clone().filter(has_value) else { continue };
            let (Some((r1, _)), Some(&y1), Some(&y2)) = (y_of(*row), anchors.fork.get(&arm.branch), anchors.top.get(lane)) else { continue };
            let parent = lane_plan.parent.clone().unwrap_or_default();
            let (px, x) = (anchors.x_of(&parent), anchors.x_of(lane));
            let shown_state = state_of(rap, &entry);
            let label = body.arm_labels.get(&arm.branch).and_then(|l| l.get(arm.index).cloned());
            let title = label.as_deref().map_or_else(
                || stroke_title(body, vd, &body_cols, place, rap, &parent, *row, &entry, &shown_state, &lane_of_cell, false, false),
                crate::svg_generator::hover_messages::state_arm_split,
            );
            let rv_of = |part: Option<&'static str>| {
                let rv = Rv::new(rv_attrs::BRANCH_LINE).state(&shown_state).var(rap.name()).rows(r1, r1);
                match part { Some(part) => rv.part(part).attrs(), None => rv.attrs() }
            };
            strokes.push(((px, y1 as f64), (x, y2 as f64)));
            let mut line = VerticalLineData {
                line_class: String::new(), hash, x1: px, x2: x, y1, y2, title, opacity: 1.0, dasharray: "none".to_owned(),
                rv: format!(" data-rv-leg=\"{lane}\"{}", rv_of(None)),
            };
            append_arm_line(&shown_state, &mut line, rap, data, output, registry, lane, &rv_of);
            entry_slants.insert(lane.clone());
        }
        // A forked arm whose path leaves (`return`, `break`, `?`) ends at its
        // exit row. Where nothing is said there (a `break` the place lives
        // on past), a stop bar marks that this arm never reaches the join.
        let mut exits_at: BTreeMap<String, usize> = BTreeMap::new();
        for b in place.boundaries.iter().filter(|b| b.structure == "fn_exit") {
            let lane = lane_at(&b.leg, b.row);
            if lane.is_empty() || b.leg.rsplit('/').next() != lane.rsplit('/').next() { continue; }
            let exit = exits_at.entry(lane).or_insert(b.row);
            *exit = (*exit).min(b.row);
        }
        // (And an arm that leaves through a `continue` or `break` written in
        // it, whose exit path's drops the model draws on the exit's row.)
        for (key, branch) in plan.iter().filter(|(key, _)| forked.contains(key)) {
            for arm in &branch.arms {
                let Some(&row) = arm.exits.iter().min() else { continue };
                let exit = exits_at.entry(arm_lane(branch.lane.as_deref().unwrap_or(""), key, arm.index)).or_insert(row);
                *exit = (*exit).min(row);
            }
        }
        for (lane, &row) in &exits_at {
            if at.contains_key(&(lane.clone(), row)) { continue; }
            if !drawn_spans.get(lane).is_some_and(|spans| spans.iter().any(|&(_, q)| q == row)) { continue; }
            let Some((r, y)) = y_of(row) else { continue };
            let y = anchors.on_lane(lane, y);
            let other = body.exits.get(&row).is_none_or(|e| e.is_empty());
            let title = crate::svg_generator::hover_messages::branch_never_reaches_merge(other);
            let entry = ensure_owner_entry(output, if data.is_struct_group { data.owner as i64 } else { -1 });
            let panel = if data.is_struct_group && data.is_member { &mut entry.1 } else { &mut entry.0 };
            panel.dots.push_str(&render_stop_bar(rap.name(), hash, r, anchors.x_of(lane), y as f64, &title));
            bottom = bottom.max(y);
        }
        // The inactive stretches of each arm of a forked branch: between
        // the fork and the join, beside another arm's code (outside the
        // arm's own rows, and the branches nested in it, whose lanes own
        // their rows), where the arm's own strokes don't run, its column
        // is drawn dashed (the default's inactive arm segment). Before
        // the arm's own rows it holds what it enters the arm with, after
        // them what it leaves the arm with (nothing, where the arm moved
        // the value out or never gave it one).
        for key in &forked {
            let branch = &plan[*key];
            // (A branch whose arms all leave has no join: its region ends
            // with its arms' rows.)
            let end = branch.join.or_else(|| branch.arms.iter().filter_map(|a| a.rows.map(|(_, hi)| hi)).max());
            let (Some(fork), Some(join)) = (branch.fork, end) else { continue };
            let Some(&fork_y) = anchors.fork.get(*key) else { continue };
            let join_y = anchors.join.get(*key).copied();
            let parent = branch.lane.clone().unwrap_or_default();
            let parent_x = anchors.x_of(&parent);
            // (What the arms are entered with: the fork cell, or where the
            // model has none the state the lane the branch leaves has at
            // the fork.)
            let at_fork = branch.fork_cell.clone()
                .or_else(|| place.plan.lanes.get(&parent).and_then(|l| l.spans.iter().filter(|s| s.from <= fork).last()).map(|s| s.state.clone()));
            let labels = body.arm_labels.get(*key).cloned().unwrap_or_default();
            for arm in &branch.arms {
                let lane = arm_lane(&parent, key, arm.index);
                let x = anchors.x_of(&lane);
                let drawn = drawn_spans.get(&lane).cloned().unwrap_or_default();
                let mut covered = drawn.clone();
                // (An arm no path runs, `if true`'s `else`, runs none of its
                // rows: it is inactive throughout.)
                let rows = arm.rows.filter(|_| arm.observed);
                covered.extend(rows.map(|(lo, hi)| (lo.max(fork), hi.min(join))).filter(|(lo, hi)| lo < hi));
                covered.extend(dividing(plan, &lane).into_iter().filter_map(|(_, n)| Some((n.fork?, n.join?))));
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
                if exits_at.contains_key(&lane) {
                    if let Some(done) = drawn.iter().map(|&(_, q)| q).filter(|&q| q > fork).max() {
                        gaps.retain(|&(from, _)| from < done);
                    }
                }
                // Where the arm's own rows are: HIR's, else its strokes'.
                let own = rows.or_else(|| Some((drawn.iter().map(|&(p, _)| p).min()?, drawn.iter().map(|&(_, q)| q).max()?)));
                let entry = at_fork.clone().filter(has_value);
                let exit = arm.exit.clone().filter(has_value);
                let label = labels.get(arm.index).cloned().unwrap_or_default();
                // (A stretch around the arm's own rows, a one-row arm's:
                // before them, and after.)
                let stretches: Vec<(usize, usize, Option<Permission>)> = gaps.into_iter().flat_map(|(p, q)| match own {
                    Some((lo, hi)) => vec![(p, q.min(lo), entry.clone()), (p.max(hi), q, exit.clone())],
                    // (An arm with no rows of its own, an implicit `else`:
                    // past its edge's effects, at its top.)
                    None => vec![(p, q, arm.entry.clone().filter(has_value).or_else(|| entry.clone()))],
                }).filter(|(p, q, _)| p < q).collect();
                for (p, q, state) in stretches {
                    let Some(state) = state else { continue };
                    let gray = match state_of(rap, &state) {
                        State::PartialPrivilege { .. } => State::PartialPrivilege { s: LineState::Gray },
                        _ => State::FullPrivilege { s: LineState::Gray },
                    };
                    let (Some((r1, y1)), Some((r2, y2))) = (y_of(p), y_of(q)) else { continue };
                    if y2 <= y1 { continue; }
                    // The other arms' code is underlined on hover where they
                    // draw strokes in this stretch.
                    let others = drawn_spans.iter().any(|(l, spans)| *l != lane
                        && leg_arms(l).iter().any(|(b, _)| b == *key)
                        && spans.iter().any(|&(a, b)| a < q && b > p));
                    let title = if label.is_empty() {
                        let entry_state = state_of(rap, &state);
                        stroke_title(body, vd, &body_cols, place, rap, &parent, fork, &state, &entry_state, &lane_of_cell, false, false)
                    }
                        else if others { crate::svg_generator::hover_messages::state_inactive_arm(&label) }
                        else { crate::svg_generator::hover_messages::state_inactive_arm_unlit(&label) };
                    // Slanted in from the fork, out to the join, vertical on
                    // the arm's column between.
                    let top = if p == fork { anchors.top.get(&lane).copied().unwrap_or(fork_y) } else { anchors.on_lane(&lane, y1) };
                    // (Not into a join the arm's scope end on the join row
                    // ends it before.)
                    let to_join = join_y.filter(|_| q == join && !ends_at(&at, &lane, join));
                    let low = match to_join { Some(join_y) => anchors.bottom.get(&lane).copied().unwrap_or(join_y), None => anchors.on_lane(&lane, y2) };
                    let mut segments = Vec::new();
                    // (An arm entered on a dot of its own already has its
                    // entry slant, in the state it entered with.)
                    if p == fork && !entry_slants.contains(&lane) { segments.push((parent_x, fork_y, x, top)); }
                    if low > top { segments.push((x, top, x, low)); }
                    if let Some(join_y) = to_join { segments.push((x, low, parent_x, join_y)); }
                    for (sx, sy, ex, ey) in segments {
                        strokes.push(((sx, sy as f64), (ex, ey as f64)));
                        let rv_of = |part: Option<&'static str>| {
                            let rv = Rv::new(rv_attrs::BRANCH_LINE).state(&gray).var(rap.name()).rows(r1, r2);
                            match part { Some(part) => rv.part(part).attrs(), None => rv.attrs() }
                        };
                        let mut line = VerticalLineData {
                            line_class: String::new(), hash, x1: sx, x2: ex, y1: sy, y2: ey, title: title.clone(), opacity: 1.0,
                            dasharray: "4 4".to_owned(), rv: String::new(),
                        };
                        append_arm_line(&gray, &mut line, rap, data, output, registry, &lane, &rv_of);
                    }
                    bottom = bottom.max(y2);
                }
            }
        }
        // A reference's bracket spans each run of its live trunk strokes.
        let mut run: Option<(usize, i64, usize, i64, State)> = None;
        let flush = |run: Option<(usize, i64, usize, i64, State)>, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>| {
            let Some((r1, y1, r2, y2, state)) = run else { return };
            if y2 - y1 < LINE_SPACE as i64 { return; }
            let mut pieces = Vec::new();
            append_reference_bracket(output, registry, &mut pieces, vd, &[], rap, data, (r1, r2), (y1, y2), &state);
        };
        for (r1, y1, r2, y2, state) in std::mem::take(&mut trunk_runs) {
            match &mut run {
                Some((_, _, end_r, end_y, st)) if *end_y == y1 && std::mem::discriminant(st) == std::mem::discriminant(&state) => {
                    *end_r = r2; *end_y = y2;
                }
                _ => { flush(run.take(), output); run = Some((r1, y1, r2, y2, state)); }
            }
        }
        flush(run.take(), output);
        let (owner_key, is_member) = if data.is_struct_group { (data.owner as i64, data.is_member) } else { (-1, false) };
        for ((leg, row), DotEntry { mut events, mut lines, drop, mark }) in at {
            let x = anchors.x_of(&leg) as i64;
            // A change the facts don't explain is only stated on a dot
            // that has nothing else to say.
            if events.len() > 1 {
                if let Some(i) = events.iter().position(|e| *e == "unexplained") {
                    events.remove(i);
                    let unexplained = format!("{}'s access changes here", styled_name_html(rap.name()));
                    lines.retain(|l| *l != unexplained);
                }
            }
            let Some((r, row_y)) = y_of(row) else { continue };
            // A fork or join dot at its branch's anchor; an arm's other dot
            // on its fork row at the top of the arm's column (the end of
            // the slant from the fork), on its join row at the bottom.
            let y = dot_y(&leg, row_y, &mark);
            bottom = bottom.max(y + 5);
            col_dots.entry((body.function.body.index, rap.name().clone(), row_y)).or_default().push(x);
            if y != row_y { dot_ys.insert((body.function.body.index, rap.name().clone(), row_y, x), y); }
            dot_points.push((x, y));
            pending_dots.push(SingleDot {
                hash,
                x,
                y,
                owner_key,
                is_member,
                var: rap.name().clone(),
                row: r,
                events,
                lines,
                drop,
                notes: Vec::new(),
                never_initialized: false,
            });
        }
    }
    // Attach `ApproxNote`s (loop one-pass notes, unreached value/exit notes,
    // source-row notes) via the shared `titles::apply_approx_notes`, then emit SVGs.
    titles::apply_approx_notes(&mut pending_dots, &vd.approx_notes, &vd.row_lines);
    for dot in pending_dots {
        let title = if dot.never_initialized {
            let name = styled_name_html(&dot.var);
            format!("A preceding closure call never returns, so {name} is never initialized and has no value to drop")
        } else {
            let base = merged_dot_title(&dot.lines.into_iter().map(|l| (None, l)).collect::<Vec<_>>());
            titles::with_approx_notes(base, &dot.notes)
        };
        let rv = Rv::new(rv_attrs::DOT).events(&dot.events).var(&dot.var).row(dot.row).drop(dot.drop).attrs();
        let svg = if dot.drop {
            let data = DropDotData {
                hash: dot.hash, dot_x: dot.x, dot_y: dot.y, title,
                p1x: dot.x - 3, p1y: dot.y - 1, p2x: dot.x + 3, p2y: dot.y - 1, p3x: dot.x, p3y: dot.y + 3,
            };
            registry.render("drop_dot_template", &WithRv { data: &data, rv }).unwrap()
        } else {
            let data = EventDotData { hash: dot.hash, dot_x: dot.x, dot_y: dot.y, title };
            registry.render("dot_template", &WithRv { data: &data, rv }).unwrap()
        };
        let entry = ensure_owner_entry(output, dot.owner_key);
        let panel = if dot.is_member { &mut entry.1 } else { &mut entry.0 };
        panel.dots.push_str(&svg);
    }
    // Arrows: the model's, drawn by the default's arrow pass (lanes, logo lanes, clearance and route
    // repair: `render_arrows_string_external_events_version`), run on the
    // model's arrows as the walk's event kinds, against these dots and
    // strokes.
    let arrows = model_arrow_events(bodies, vd, &columns, &|row| y_of(row), &col_dots, &dot_ys);
    let positions: BTreeSet<(i64, i64)> = dot_points.iter().copied().collect();
    let (legs, cols): (Vec<_>, Vec<_>) = strokes.iter().copied().partition(|((x1, _), (x2, _))| (x1 - x2).abs() > 0.5);
    let (painted, width) = render_given_arrows(output, vd, layout, registry, arrows.events, arrows.ends, arrows.titles, arrows.loans, arrows.named_ends, arrows.end_ys, col_lanes, positions, legs, cols, width);
    (bottom.max(painted.ceil() as i64), width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leg_labels_split_into_branch_and_arm() {
        assert_eq!(leg_arms(""), vec![]);
        assert_eq!(leg_arms("17.0/23.1"), vec![("17".to_owned(), 0), ("23".to_owned(), 1)]);
    }

    #[test]
    fn fact_names_read_as_written() {
        assert_eq!(shown("as_bytes()").as_deref(), Some("as_bytes"));
        assert_eq!(shown("*s").as_deref(), Some("s"));
        assert_eq!(shown("_0"), None);
        assert_eq!(shown("<operand>"), None);
    }

    #[test]
    fn only_values_in_use_are_stroked() {
        let p = |init, live| Permission { init, partial: false, shared: false, mutable: false, reference_live: live };
        assert!(has_value(&p("own", None)));
        assert!(has_value(&p("maybe", None)));
        assert!(!has_value(&p("moved", None)));
        assert!(!has_value(&p("own", Some(false))));
    }
}
