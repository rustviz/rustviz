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
use crate::facts::draw_model::{Arrow, BodyModel, EffectKind as Fx, Interval, Lender, ModelBoundary, Permission, Selection};

/// One function's model with what the renderer needs beside it: the
/// fork and join rows of each branch (by the leg label's branch key) and
/// the walk's annotations for the body.
pub(crate) struct SingleBody {
    pub fn_line: usize,
    pub model: BodyModel,
    pub branches: BTreeMap<String, (Option<usize>, Option<usize>)>,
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
    /// Each place's state at each branch's join (the join cell), by
    /// (place, branch key): what the line shows from the join on. An
    /// adapter: the model's intervals have no point at a join row.
    pub join_states: BTreeMap<(String, String), Permission>,
    /// The ways out on each source row (`break`, `continue`, `return`,
    /// `?`), for the path-conditioned dots of D10.
    pub exits: BTreeMap<usize, Vec<Exit>>,
    /// The lines of the loop or block each `break` or `continue` on a
    /// source line leaves (its target expression's first and last line).
    pub exit_scopes: BTreeMap<usize, Vec<(usize, usize)>>,
    /// Each user variable's declaration line, by MIR local.
    pub decl_lines: BTreeMap<usize, usize>,
    /// Each loan's kind (mutable?), by loan id, from its `Borrow` fact: a
    /// release's kind is its loan's.
    pub loan_kinds: BTreeMap<usize, bool>,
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

/// The loop or block each `break` and `continue` of a body leaves, by the
/// source line it is written on: the target expression's line span.
pub(crate) fn exit_scopes(tcx: rustc_middle::ty::TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> BTreeMap<usize, Vec<(usize, usize)>> {
    struct V<'tcx> { tcx: rustc_middle::ty::TyCtxt<'tcx>, out: BTreeMap<usize, Vec<(usize, usize)>> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            use rustc_hir::ExprKind;
            let target = match e.kind {
                ExprKind::Break(dest, _) | ExprKind::Continue(dest) => dest.target_id.ok(),
                _ => None,
            };
            if let Some(rustc_hir::Node::Expr(t)) = target.map(|t| self.tcx.hir_node(t)) {
                let sm = self.tcx.sess.source_map();
                let span = t.span.source_callsite();
                let lines = (sm.lookup_char_pos(span.lo()).line, sm.lookup_char_pos(span.hi()).line);
                let row = self.out.entry(sm.lookup_char_pos(e.span.lo()).line).or_default();
                if !row.contains(&lines) { row.push(lines); }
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

/// The adapter for join cells: every named place's state at every join.
pub(crate) fn join_states(
    facts: &crate::facts::BodyFacts, table: &crate::facts::table::StateTable,
    function: crate::facts::table::FunctionStart,
) -> BTreeMap<(String, String), Permission> {
    let mut locals: BTreeMap<&str, BTreeSet<rustc_middle::mir::Local>> = BTreeMap::new();
    for c in &facts.columns { locals.entry(c.name.as_str()).or_default().insert(c.local); }
    let mut branches: Vec<rustc_hir::HirId> = Vec::new();
    for switch in &facts.switches {
        if let Some(b) = switch.branch { if !branches.contains(&b) { branches.push(b); } }
    }
    let mut out = BTreeMap::new();
    for (name, set) in &locals {
        let column = crate::facts::table::RowPlanColumn { name, local: None, locals: Some(set), synthetic: None };
        for branch in &branches {
            if let Some(cell) = table.row_plan_join(function, column, *branch) {
                out.insert((name.to_string(), format!("{:?}", branch.local_id)), permission_of(cell.cell));
            }
        }
    }
    out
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

/// The branch keys of a body's `for` loop heads: the `match` on the
/// iterator's `next()` that the loop desugars to (`MatchSource::ForLoopDesugar`),
/// with the last line of the loop it is the head of and the index of its
/// arm that runs the body (the one that isn't a `break`).
pub(crate) fn loop_heads(tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts) -> BTreeMap<String, (usize, usize)> {
    use rustc_hir::{ExprKind, LoopSource, MatchSource, Node};
    facts.switches.iter().filter_map(|switch| switch.branch).filter_map(|branch| {
        let Node::Expr(rustc_hir::Expr { kind: ExprKind::Match(_, arms, MatchSource::ForLoopDesugar), .. }) = tcx.hir_node(branch) else { return None };
        let body_arm = arms.iter().position(|arm| !matches!(arm.body.kind, ExprKind::Break(..)))?;
        let span = tcx.hir_parent_iter(branch).find_map(|(_, node)| match node {
            Node::Expr(rustc_hir::Expr { kind: ExprKind::Loop(_, _, LoopSource::ForLoop, _), span, .. }) => Some(*span),
            _ => None,
        })?;
        Some((format!("{:?}", branch.local_id), (tcx.sess.source_map().lookup_char_pos(span.source_callsite().hi()).line, body_arm)))
    }).collect()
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

/// The fork row (the branch's first test) and join row of every branch
/// of a body, keyed like `draw_model::leg_label`'s branch component.
pub(crate) fn branch_rows(
    tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts,
    table: &crate::facts::table::StateTable, def_id: rustc_span::def_id::DefId,
) -> BTreeMap<String, (Option<usize>, Option<usize>)> {
    let mut out: BTreeMap<String, (Option<usize>, Option<usize>)> = BTreeMap::new();
    let mut seen: Vec<rustc_hir::HirId> = Vec::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let span = body.source_info(switch.edge.switch).span.source_callsite();
        let line = tcx.sess.source_map().lookup_char_pos(span.lo()).line;
        let key = format!("{:?}", branch.local_id);
        let entry = out.entry(key).or_insert((Some(line), None));
        entry.0 = entry.0.map_or(Some(line), |row| Some(row.min(line)));
        if !seen.contains(&branch) {
            seen.push(branch);
            entry.1 = table.join_row(def_id, branch);
        }
    }
    out
}

const ARM_DX: f64 = 22.0;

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

/// The model's arrows as the walk's event kinds, for the default's
/// arrow pass (`render_given_arrows`): column to column a move, copy,
/// borrow or borrow end; to or from a call, the call's function (the
/// walk's own `Function` place for it); to the caller, `Caller`. Each
/// gets an id no walk event has. Rows are display rows.
fn model_arrow_events(
    bodies: &[SingleBody], vd: &VisualizationData, columns: &BTreeMap<(usize, String), (u64, f64)>,
    y_of: &dyn Fn(usize) -> Option<(usize, i64)>,
    col_dots: &BTreeMap<(usize, String, i64), Vec<i64>>,
    dot_ys: &BTreeMap<(usize, String, i64, i64), i64>,
) -> (Vec<(usize, ExternalEvent)>, BTreeMap<(usize, u64), i64>, BTreeMap<usize, String>, BTreeMap<(usize, u64), i64>) {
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
    let mut end_ys: BTreeMap<(usize, u64), i64> = BTreeMap::new();
    let mut next_id = GIVEN_ARROW_IDS;
    for body in bodies {
        // (A call, `len()`, is never a column, even one its result is
        // bound to: `let len = v.len();` lends `v` to the call.)
        let column = |name: &str| (!name.ends_with("()")).then(|| shown(name)).flatten().and_then(|n| columns.get(&(body.fn_line, n)))
            .and_then(|(hash, _)| vd.timelines.get(hash)).map(|t| ResourceTy::Value(t.resource_access_point.clone()));
        let is_caller = |name: &str| name == "the caller" || name == "caller" || name == "_0";
        let callee = |name: &str| name.trim_end_matches("()").to_owned();
        // A call the walk names reuses its `Function` place; one it doesn't
        // (a call it folds into another event: `s.as_bytes()` stored in
        // `bytes`, an iterator adapter, an implicit `index`) gets one of
        // its own, as the walk would make it.
        // (Only a call: `f()`, or a path the walk names. A temporary, an
        // operand or a projection of a call's result (`<temp>`,
        // `(f()_as_Some).0`) isn't one.)
        let mut function = |name: &str, record_call: Option<&str>| {
            // (A call's result comes from its plain name, `String::from`;
            // an argument goes to `drop()`.)
            // Only the callee of the arrow's MIR occurrence (its record's
            // `Call` terminator): never a projected place (`list[_]`), a
            // staging copy before the call, or a closure named as a call.
            let name = callee(name);
            let last = |s: &str| s.rsplit("::").next().unwrap_or(s).to_owned();
            if !record_call.is_some_and(|c| last(c) == last(&name)) { return None; }
            Some(ResourceTy::Value(fns.get(&name).cloned().unwrap_or_else(|| {
                // (A small hash after every place's: the colour CSS has a
                // rule per hash up to the largest.)
                let next = next_hash + made.len() as u64;
                let hash = *made.entry(name.clone()).or_insert(next);
                ResourceAccessPoint::Function(crate::svg_generator::data::Function {
                    mir_result: false, mir_constructor: false, operator: false, call_receiver: None, receiver_has_empty_args: false,
                    inline_closure: false, callable_result: false, result_path: Vec::new(), result_is_resource: false, result_try: None,
                    name, hash, drops_arg: Default::default(), rc_call: None, cast_to: None, inside: None,
                })
            })))
        };
        // A parameter's value comes from the caller: the default's L into
        // its first dot.
        for (name, place) in &body.model.places {
            let Some(b) = place.boundaries.iter().find(|b| b.structure == "fn_entry" && b.effects.contains(&Fx::Init)) else { continue };
            let Some(param) = shown(name).and_then(|n| columns.get(&(body.fn_line, n)))
                .and_then(|(hash, _)| vd.timelines.get(hash)).map(|t| t.resource_access_point.clone()) else { continue };
            let Some((r, y)) = y_of(b.row) else { continue };
            let id = next_id;
            next_id += 1;
            if let Some(x) = shown(name).and_then(|n| col_dots.get(&(body.fn_line, n, y))).and_then(|v| v.first()) {
                ends.insert((id, *param.hash()), *x);
            }
            out.push((r, ExternalEvent::InitRefParam { param, id, own_param: None, in_pattern: None, rest: None }));
        }
        if std::env::var_os("RV3_ARROWS_DUMP").is_some() {
            for arrow in &body.model.arrows { eprintln!("RV3_ARROWS_DUMP fn {} {:?}", body.fn_line, arrow); }
            for rec in &body.model.arrow_records { eprintln!("RV3_RECORD_DUMP fn {} {:?} at {:?} place {:?} label {:?} projected {} transfer {} edge {:?} call {:?}",
                body.fn_line, rec.arrow, rec.at, rec.place, rec.place_label, rec.projected, rec.transfer, rec.edge, rec.call); }
        }
        // The calls MIR makes on each row (records at a `Call` terminator).
        let row_calls: BTreeSet<(usize, String)> = body.model.arrow_records.iter()
            .filter_map(|r| Some((arrow_row(&r.arrow), r.call.as_deref()?.rsplit("::").next()?.to_owned()))).collect();
        for arrow in &body.model.arrows {
            // The arrow's MIR occurrences (A's records, arrj1): the one at a
            // call names the callee; the transferred place and its
            // projection label the arrow.
            let recs: Vec<&crate::facts::draw_model::ArrowRecord> = body.model.arrow_records.iter().filter(|r| r.arrow == *arrow).collect();
            // (A loan made for a call's argument, `three(&mut x)`, is
            // recorded at its `&mut x`: the call on its row takes it.)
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
            let result_call = recs.iter().filter(|r| r.edge.is_some()).find_map(|r| r.call.clone());
            let rec = recs.iter().find(|r| r.call.is_some()).or(recs.first()).copied();
            // The place the record names, when the column it's drawn on is
            // another (a pointee `*b` drawn on `b`'s column, a field `p.a`
            // moved out of `p`).
            let named = rec.filter(|r| r.projected && matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. } | Arrow::Borrow { .. }))
                .and_then(|r| r.place_label.clone())
                // (compared with the column the endpoint is drawn on)
                .filter(|label| match arrow {
                    Arrow::Move { from, .. } | Arrow::Copy { from, .. } => shown(from).as_deref() != Some(label.as_str()),
                    Arrow::Borrow { lender, .. } => shown(lender).as_deref() != Some(label.as_str()),
                    _ => false,
                });
            // A holder that is a pointee (`*b = &x` stores into what b points to).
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
                    // A release starts on its holder only while the holder is
                    // live (D12: a dead holder's end is stated on the lender's dot).
                    // (A loan taken and released on one row, `match &t { s =>
                    // println!("{}", s) }`: the holder is live within the row.)
                    let one_row = body.model.arrows.iter().any(|a| matches!(a, Arrow::Borrow { lender: ln, holder: h, row: r, .. }
                        if h == holder && r == row && shown(ln).as_deref() == Some(l.as_str())));
                    if !holder_live_at(body, holder, *row) && !one_row { continue; }
                    (holder.clone(), l.clone())
                }
                _ => continue,
            };
            // D13: an arrow to or from a call the desugaring makes (the
            // `for` loop's `into_iter`/`next`, a closure's `Fn*` dispatch,
            // `?`'s `branch`/`from_residual`, an implicit `index`) is folded
            // into the written construct's mark (the column's dot says it);
            // a `()` handed back to the caller isn't drawn.
            let row = arrow_row(arrow);
            if [&from, &to].iter().any(|n| column(n).is_none() && protocol(body, &vd.source_lines, row, n).is_some()) { continue; }
            if is_caller(&to) && column(&from).is_none() && returns_unit(&vd.source_lines, body.fn_line) { continue; }
            // (A projected place with a column of its own, `p.a`, is drawn
            // from that column.)
            // (A pointee, `*b`, is never its reference's own column.)
            let own_column = |l: &str| !l.starts_with('*') && !l.starts_with('(') && column(l).is_some();
            let from = match &named { Some(l) if own_column(l) => l.clone(), _ => from };
            // A macro's borrow or move is stated on the column's dot.
            if callee(&from).ends_with('!') || callee(&to).ends_with('!') { continue; }
            let Some((r, y)) = y_of(arrow_row(arrow)) else { continue };
            // A column's end is one of its dots on the row (else the
            // arrow has nothing to meet, and isn't drawn).
            let dots_of = |name: &str| shown(name).and_then(|n| col_dots.get(&(body.fn_line, n, y)));
            let (from_dots, to_dots) = (dots_of(&from), dots_of(&to));
            if column(&from).is_some() && from_dots.is_none() || column(&to).is_some() && to_dots.is_none() { continue; }
            let from_ty = column(&from).or_else(|| function(&from, result_call.as_deref()));
            let to_ty = if is_caller(&to) { Some(ResourceTy::Caller) } else { column(&to).or_else(|| function(&to, record_call.as_deref())) };
            let (from_name, to_name) = (from.clone(), to.clone());
            let (Some(from), Some(to)) = (from_ty, to_ty) else { continue };
            // (One call's result into another call, `shout(String::from("u"))`,
            // is drawn too, as the default draws it.)
            // (A column's arrow to itself: a capture or reborrow its dot
            // states; a borrow's end on itself is the default's stub.)
            if !matches!(arrow, Arrow::Release { .. }) && from.extract_rap().zip(to.extract_rap()).is_some_and(|(a, b)| a.hash() == b.hash()) { continue; }
            let to_fn = matches!(to, ResourceTy::Value(ResourceAccessPoint::Function(_)));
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
            // (and its y, where that dot sits off the row's line)
            for (name, rap, x) in [(&from_name, from.extract_rap(), fx), (&to_name, to.extract_rap(), tx)] {
                if let (Some(n), Some(rap), Some(x)) = (shown(name), rap, x) {
                    if let Some(&dy) = dot_ys.get(&(body.fn_line, n, y, x)) { end_ys.insert((id, *rap.hash()), dy); }
                }
            }
            // A value of a `Copy` type is copied, not moved, as the default
            // words it: a call's `u32` result into `v`, a shared reference
            // passed on. (MIR moves a call's result into its destination;
            // the source keeps its value either way.)
            let copy_type = |ty: &ResourceTy| ty.extract_rap().is_some_and(|rap| !rap.is_fn()
                && (rap.is_copy_owner() || matches!(rap, ResourceAccessPoint::StaticRef(_))));
            let copied = matches!(arrow, Arrow::Move { .. } | Arrow::Return { .. })
                && (rec.is_some_and(|r| r.transfer == "copy") || copy_type(&from)
                    || matches!(to, ResourceTy::Caller) && returns_copy(&vd.source_lines, body.fn_line) || matches!(from, ResourceTy::Value(ResourceAccessPoint::Function(_))) && copy_type(&to));
            let ev = match arrow {
                Arrow::Move { .. } | Arrow::Return { .. } if copied => ExternalEvent::Copy {
                    from, to, is_partial: false, into_closure: false, closure_value: false, into_ctor: None, pointee: None,
                    id, break_alt: None, of_const: None },
                Arrow::Move { .. } | Arrow::Return { .. } => ExternalEvent::Move {
                    carried_with: None, from, to, is_partial: false, into_closure: false, loop_head: Default::default(),
                    via_try: None, id, break_alt: None, break_out: false, closure_value: false },
                Arrow::Copy { .. } => ExternalEvent::Copy {
                    from, to, is_partial: false, into_closure: false, closure_value: false, into_ctor: None, pointee: None,
                    id, break_alt: None, of_const: None },
                Arrow::Borrow { kind, .. } if to_fn && *kind == "mut" => ExternalEvent::PassByMutableReference {
                    manually_takes: false, terminal: None, from, to, is_reborrow: false, ends_at_call: true,
                    implicit: crate::svg_generator::data::ImplicitRef::No, stored_in: Default::default(), result_keeps_borrow: false, break_alt: None,
                    of_ref_var: false, deep: None, id },
                Arrow::Borrow { .. } if to_fn => ExternalEvent::PassByStaticReference {
                    from, to, implicit: crate::svg_generator::data::ImplicitRef::No, refcell_borrow_mut: false, pointee_interior_mut: false,
                    stored_in: Default::default(), result_keeps_borrow: false, break_alt: None, still_borrowed_by: Vec::new(),
                    of_ref_var: false, deep: None, id },
                Arrow::Borrow { kind, .. } if *kind == "mut" => ExternalEvent::MutableBorrow {
                    from, to, is_partial: false, is_reborrow: false, break_alt: None, via: None, id, of_ref_var: false },
                Arrow::Borrow { .. } => ExternalEvent::StaticBorrow {
                    from, to, is_partial: false, is_reborrow: false, break_alt: None, via: None, id, of_ref_var: false },
                Arrow::Release { loan, .. } if body.loan_kinds.get(loan).copied().unwrap_or(false) => ExternalEvent::MutableDie {
                    from, to, slot: 0, id, static_lender: None, still_borrowed_by: Vec::new(), of_ref_var: false, exhaustion: Vec::new() },
                Arrow::Release { .. } => ExternalEvent::StaticDie {
                    from, to, slot: 0, id, static_lender: None, still_borrowed_by: Vec::new(), of_ref_var: false, exhaustion: Vec::new() },
            };
            // A closure's unique capture (`&uniq`, rustc's kind for a
            // closure writing through a `&mut` it captures) isn't an
            // ordinary shared borrow.
            let named = named.filter(|l| !own_column(l));
            let named = named.or_else(|| to_place.is_some().then(|| ResourceAccessPoint_extract(&ev).0.name()));
            if unique {
                let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                titles.insert(id, crate::svg_generator::hover_messages::unique_closure_capture(from_ty, to_ty));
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
    (out, ends, titles, end_ys)
}

/// D13: a call the compiler's desugaring makes on a source line, not
/// one the student wrote there (the callee isn't written on the line).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Protocol { ForLoop, Call, Try, Index }

fn protocol(body: &SingleBody, source: &[String], line: usize, callee: &str) -> Option<Protocol> {
    let callee = callee.trim_end_matches("()");
    let last = callee.rsplit("::").next().unwrap_or(callee);
    // The model's tag (A's `ArrowRecord::protocol`, from the call's lang
    // item) decides where there is one: a call on this row to this callee.
    let tagged = body.model.arrow_records.iter().filter(|r| arrow_row(&r.arrow) == line
        && r.call.as_deref().is_some_and(|c| c.rsplit("::").next() == Some(last)));
    let mut any_call = false;
    let mut tag = None;
    for r in tagged {
        any_call = true;
        tag = tag.or(match r.protocol {
            Some("for-loop") => Some(Protocol::ForLoop),
            Some("try") => Some(Protocol::Try),
            Some("closure-call") => Some(Protocol::Call),
            _ => None,
        });
    }
    let text = source.get(line.checked_sub(1)?)?;
    // (A tagged call the student wrote out, `v.into_iter()`, `f.call(..)`,
    // stays a call.)
    if let Some(t) = tag {
        return (!text.contains(&format!(".{last}(")) && !text.contains(&format!("::{last}("))).then_some(t);
    }
    // (Untagged calls aren't folded; an implicit `index` has no tag, so the
    // source decides it.)
    if any_call && !matches!(last, "index" | "index_mut") { return None; }
    let written = text.contains(&format!("{last}("));
    match last {
        "into_iter" | "next" if !written && text.contains("for ") => Some(Protocol::ForLoop),
        "call" | "call_mut" | "call_once" if !text.contains(&format!(".{last}(")) => Some(Protocol::Call),
        "branch" | "from_residual" if !written && text.contains('?') => Some(Protocol::Try),
        "index" | "index_mut" if !written => Some(Protocol::Index),
        _ => None,
    }
}

/// D13: a function whose signature returns `()` (no `->` before its body):
/// a call's result handed back from it is the unit value, not a transfer.
fn returns_unit(source: &[String], fn_line: usize) -> bool {
    let mut header = String::new();
    for text in source.iter().skip(fn_line.saturating_sub(1)).take(12) {
        header.push_str(text);
        if text.contains('{') { break; }
    }
    !header.is_empty() && !header.split('{').next().unwrap_or("").contains("->")
}

/// A function whose signature returns a `Copy` type the source names
/// outright (a primitive scalar or a shared reference): a call's result it
/// hands back is copied to the caller, as the default words it.
fn returns_copy(source: &[String], fn_line: usize) -> bool {
    let mut header = String::new();
    for text in source.iter().skip(fn_line.saturating_sub(1)).take(12) {
        header.push_str(text);
        if text.contains('{') { break; }
    }
    let Some(ret) = header.split('{').next().and_then(|h| h.rsplit_once("->")).map(|(_, r)| r.split(" where").next().unwrap_or("").trim().to_owned()) else { return false };
    const SCALARS: [&str; 17] = ["usize", "isize", "u8", "u16", "u32", "u64", "u128", "i8", "i16", "i32", "i64", "i128", "f32", "f64", "bool", "char", "()"];
    SCALARS.contains(&ret.as_str()) || ret.starts_with('&') && !ret.starts_with("&mut")
}

/// A holder is live at `row` while its place has a value on some leg
/// just before it (the rule for a release arrow's start, After round B).
fn holder_live_at(body: &SingleBody, holder: &str, row: usize) -> bool {
    shown(holder).and_then(|h| body.model.places.get(&h)).is_some_and(|place| place.legs.values()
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

/// The state that holds on both of two paths: a value on one path only
/// is a `maybe`, a part moved on either is a partial move, a loan on
/// either restricts the place.
fn merge_paths(a: Permission, b: Permission) -> Permission {
    let init = match (a.init, b.init) {
        (x, y) if x == y => x,
        ("own", "partly") | ("partly", "own") => "partly",
        _ => "maybe",
    };
    Permission {
        init, partial: a.partial || b.partial, shared: a.shared || b.shared, mutable: a.mutable || b.mutable,
        reference_live: if a.reference_live == b.reference_live { a.reference_live } else { None },
    }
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

/// A stroke's sentence, from `hover_messages`'s state templates.
fn line_title(rap: &ResourceAccessPoint, p: &Permission, had_value: bool) -> String {
    use crate::svg_generator::hover_messages as hm;
    let name = rap.name();
    let n = styled_name_html(name);
    if p.init == "maybe" {
        // The model's permission has no cause; a place that held a value
        // on an earlier row was moved on some path, else it wasn't
        // assigned on every path.
        return hm::state_maybe(name, Some(if had_value { "moved" } else { "unassigned" }));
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

/// Display name of a fact place: a call result `f()` reads as `f`.
fn shown(name: &str) -> Option<String> {
    if name.starts_with('<') || name.starts_with('_') && name[1..].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(name.trim_end_matches("()").trim_start_matches('*').to_owned())
}

struct Ctx<'a> {
    body: &'a SingleBody,
    source: &'a [String],
    rap: &'a ResourceAccessPoint,
    place: &'a crate::facts::draw_model::PlaceModel,
}

impl Ctx<'_> {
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

    fn syntax(&self, row: usize, kind: AnnKind, field: &str) -> Option<String> {
        self.annotations(row, kind).into_iter().flat_map(|a| a.ingredients.iter()).find_map(|i| match i {
            Ingredient::Syntax { field: f, value } if *f == field => Some(value.clone()),
            _ => None,
        })
    }

    fn arrows_at(&self, row: usize) -> impl Iterator<Item = &Arrow> {
        self.body.model.arrows.iter().filter(move |a| arrow_row(a) == row)
    }

    /// The kinds (mutable?) of the loans released at `row` where `name` is
    /// the lender (`lender`) or the holder: each release's loan is the
    /// latest borrow between the same two places at or before the row.
    /// D13: the desugared call (not written on the row) whose result the
    /// place receives on `row`.
    fn init_protocol(&self, row: usize) -> Option<Protocol> {
        let name = self.rap.name();
        self.arrows_at(row).find_map(|a| match a {
            Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } if to == name
                && !self.body.model.places.contains_key(from) => protocol(self.body, self.source, row, from),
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

    /// The dot's event names (`data-rv-event`) and sentences.
    #[allow(clippy::too_many_arguments)]
    fn dot(&self, b: &ModelBoundary, starts: bool, before: Option<&Permission>, continues: bool, reassigned: bool, joined_own: bool, leaves_undivided: bool) -> (Vec<&'static str>, Vec<String>) {
        let name = self.rap.name();
        let n = styled_name_html(name);
        let res = noun(self.rap);
        let mut events = Vec::new();
        let mut lines = Vec::new();
        match b.structure {
            "fork" => { events.push("branch"); lines.push(format!("{n} has a separate timeline path for each branch of this conditional")); }
            "join" => {
                events.push("branch_join");
                // Owned, whole, at the join: no branch above moved it.
                lines.push(if joined_own { crate::svg_generator::hover_messages::event_dot_branch_merge_unchanged(name) }
                    else { "The conditional above ends here".to_owned() });
            }
            _ => {}
        }
        let mine = |a: &&Arrow| match a {
            Arrow::Move { from, .. } | Arrow::Copy { from, .. } | Arrow::Return { from, .. } => from == name,
            _ => false,
        };
        // A move on a place that has no value before it is the place
        // receiving the moved value (a `break` value or a branch value
        // moved into it): its initialization, not a move out.
        let gains_value = Some(self.place).is_some_and(|place| place.legs.iter()
            .filter(|(l, _)| **l == b.leg || l.is_empty() || b.leg.starts_with(&format!("{l}/")))
            .any(|(_, ivs)| ivs.iter().any(|iv| iv.from == b.row && iv.to > b.row && has_value(&iv.state))));
        // (A place with no value before the row can't be moved out of; on
        // an exit path its value arrives where the `break` lands.)
        let moved_in = !self.arrows_at(b.row).any(|a| mine(&a)) && (!before.is_some_and(has_value) && (gains_value || leaves_undivided)
            // or a value moved into it on this row (`(x, n) = match … { … }`).
            || self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to == name))
            // or the move leaves it holding its value on this path (no
            // state without a value observed at the row: an arm's value
            // headed into it, `(x, n) = match k { 0 => (s, 1), … }`).
            || self.place.legs.get(&b.leg).is_some_and(|ivs| {
                let at: Vec<_> = ivs.iter().filter(|iv| iv.from == b.row).collect();
                !at.is_empty() && at.iter().all(|iv| has_value(&iv.state))
            }));
        // A drop on a row where the place gets its next value is the old
        // value's (an assignment, `t = (t.1, t.0)`), not its scope's end;
        // and a value moved out on the same row first has nothing left
        // to drop.
        // D10: an arm that leaves, on a column that doesn't fork there,
        // states what its exit path does at the exit row, conditioned on
        // that path; the stroke goes on for the other path.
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
        // (On an exit path a drop is the exit's, stated below, not a
        // reassignment's.)
        let reassigned = (reassigned || gains_value) && exit_cond.is_none();
        // (The move can be a boundary of its own on the same row and leg.)
        let moved_here = b.effects.contains(&Fx::Move) && !moved_in
            || (before.is_some_and(has_value) || self.arrows_at(b.row).any(|a| mine(&a)))
                && Some(self.place).is_some_and(|place| place.boundaries.iter()
                .any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Move)));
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
                    use crate::svg_generator::hover_messages as hm;
                    lines.push(if self.rap.is_ref() {
                        hm::event_dot_init_param(name)
                    } else if self.rap.is_copy_owner() {
                        hm::event_dot_copy_init_from_caller(name)
                    } else {
                        hm::event_dot_owner_init_from_caller(name)
                    });
                }
                Fx::Init if !self.rap.is_ref() && !self.rap.holds_value() && !self.arrows_at(b.row).any(|a| matches!(a,
                    Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to == name)) => {
                    events.push("acquire");
                    lines.push(crate::svg_generator::hover_messages::event_dot_acquire(name));
                }
                Fx::Init if self.rap.is_ref() => {
                    // A reference's value is the loan it receives: the
                    // borrow clause on this dot says it.
                    events.push("acquire");
                }
                Fx::Init if self.rap.is_copy_owner() => {
                    events.push("acquire");
                    lines.push(crate::svg_generator::hover_messages::event_dot_acquire_copyable(name));
                }
                Fx::Init if !self.rap.holds_value() => {
                    events.push("acquire");
                    lines.push(crate::svg_generator::hover_messages::event_dot_acquire(name));
                }
                Fx::Init => {
                    events.push("acquire");
                    let from = self.arrows_at(b.row).find_map(|a| match a {
                        Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } if to == name => shown(from),
                        _ => None,
                    });
                    lines.push(match (self.rap.is_ref(), from) {
                        (true, _) => format!("{n} is given a reference"),
                        (false, Some(f)) if self.rap.holds_value() => format!("{n} is given a copy of {}'s value", styled_name_html(&f)),
                        (false, Some(f)) => format!("{n} takes over {}'s {res}", styled_name_html(&f)),
                        (false, None) if self.rap.is_copy_owner() => crate::svg_generator::hover_messages::event_dot_acquire_copyable(name),
                        (false, None) => format!("{n} acquires ownership of a {res}"),
                    });
                }
                Fx::Move => {
                    events.push(if exit_cond.is_some() { "exit_path_move" } else { "move" });
                    let to = self.arrows_at(b.row).filter(mine).find_map(|a| match a {
                        Arrow::Return { .. } => Some("the caller".to_owned()),
                        Arrow::Move { to, .. } => shown(to),
                        _ => None,
                    }).or_else(|| self.macro_or_callee(b.row, AnnKind::Move).map(|(c, _)| c));
                    let folded = to.as_deref().and_then(|to| protocol(self.body, self.source, b.row, to));
                    // (the desugared callee stays named, in parentheses)
                    let via = to.as_deref().map(|to| format!(" ({})", styled_name_html(to))).unwrap_or_default();
                    lines.push(match (to.clone(), folded) {
                        // D13: the desugared call folded into the written construct.
                        (_, Some(Protocol::ForLoop)) => format!("{n}'s {res} is moved into the `for` loop's iterator{via}"),
                        (_, Some(Protocol::Try)) => format!("{n}'s {res} is moved into the `?` operator{via}"),
                        (_, Some(Protocol::Call)) => format!("{n} is moved into the call {}{via}: a closure called by value (`FnOnce`) is used up by the call", styled_name_html(&format!("{name}()"))),
                        (_, Some(Protocol::Index)) => format!("{n}'s {res} is moved into the indexing{via}"),
                        (Some(to), None) => format!("{n}'s {res} is moved to {}", styled_name_html(&to)),
                        (None, None) => crate::svg_generator::hover_messages::event_dot_move_to(name, self.rap.holds_value()),
                    });
                }
                Fx::Copy => {
                    let source = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Copy { from, .. } | Arrow::Return { from, .. } if from == name));
                    if source {
                        events.push("duplicate");
                        lines.push(crate::svg_generator::hover_messages::event_dot_copy_to(name));
                    } else {
                        events.push("copy");
                        lines.push(format!("{n} is given a copy of a value"));
                    }
                }
                Fx::Borrow => {
                    // Every loan the place gives on this row, one per kind
                    // (a shared reborrow for `deref` and a mutable one for
                    // `iter_mut` are both stated, so their ends match).
                    let mut lends: Vec<(String, &'static str)> = Vec::new();
                    for a in self.arrows_at(b.row) {
                        if let Arrow::Borrow { lender, holder, kind, .. } = a {
                            if shown(lender).as_deref() == Some(name.as_str()) && !lends.iter().any(|(_, k)| k == kind) {
                                lends.push((holder.clone(), *kind));
                            }
                        }
                    }
                    let hold = self.arrows_at(b.row).find_map(|a| match a {
                        Arrow::Borrow { holder, kind, .. } if holder == name => Some(*kind),
                        _ => None,
                    });
                    for (holder, kind) in lends.iter().cloned() {
                        let mutable = kind == "mut";
                        events.push(if mutable { "mutable_lend" } else { "static_lend" });
                        // D13: a loan to a desugared call is stated as the
                        // written construct's (the call's own wording isn't).
                        // (A loan a macro takes, `println!` reading `s.v[0]`,
                        // stays the macro's: that's what was written.)
                        let macro_by = self.macro_or_callee(b.row, AnnKind::Lend { mutable }).filter(|(c, _)| c.ends_with('!'));
                        if let Some(p) = protocol(self.body, self.source, b.row, &holder).filter(|_| macro_by.is_none()) {
                            let how = if mutable { "mutably" } else { "immutably" };
                            let via = format!(" ({})", styled_name_html(holder.trim_end_matches("()")));
                            let what = match p {
                                Protocol::ForLoop => format!("the `for` loop's iterator{via}"),
                                Protocol::Call => format!("the call {}{via}", styled_name_html(&format!("{name}()"))),
                                Protocol::Try => format!("the `?` operator{via}"),
                                Protocol::Index => format!("the indexing{via}"),
                            };
                            lines.push(if mutable { format!("{n}'s {res} is {how} borrowed by {what}; {n} can't be used while the borrow is live") }
                                else { format!("{n}'s {res} is {how} borrowed by {what}; {n} is read-only while the borrow is live") });
                            continue;
                        }
                        let by = self.macro_or_callee(b.row, AnnKind::Lend { mutable }).map(|(c, _)| c)
                            .or_else(|| shown(&holder)).unwrap_or_else(|| "a reference".to_owned());
                        lines.push(if mutable {
                            crate::svg_generator::hover_messages::event_dot_mut_lend(name, &by, self.rap.holds_value())
                        } else {
                            crate::svg_generator::hover_messages::event_dot_static_lend(name, &by, false, self.rap.holds_value())
                        });
                        if let Some(implicit) = self.syntax(b.row, AnnKind::Lend { mutable }, "implicit") {
                            let callee = self.macro_or_callee(b.row, AnnKind::Lend { mutable });
                            if implicit.starts_with("FormatArg") {
                                if let Some((m, _)) = callee {
                                    lines.push(format!("{} borrows {n} for formatting through an implicit shared reference, so {n} isn't moved", styled_name_html(&m)));
                                }
                            } else if implicit.starts_with("Receiver") {
                                if let Some((c, _)) = callee {
                                    let how = if mutable { "mutable" } else { "shared" };
                                    lines.push(format!("{n} is passed to {} by {how} reference (as self, implicitly borrowed)", styled_name_html(&c)));
                                }
                            }
                        }
                    }
                    if !lends.is_empty() {
                        // (stated above)
                    } else if let Some(kind) = hold {
                        let mutable = kind == "mut";
                        events.push(if mutable { "mutable_borrow" } else { "static_borrow" });
                        let pointee_value = self.rap.points_to_copy();
                        lines.push(if mutable {
                            crate::svg_generator::hover_messages::event_dot_mut_borrow(name, pointee_value)
                        } else {
                            crate::svg_generator::hover_messages::event_dot_static_borrow(name, pointee_value)
                        });
                    } else if before.is_some_and(has_value) {
                        events.push("static_lend");
                        lines.push(format!("{n} is borrowed here"));
                    }
                    // (A loan held by a part of a value not built yet,
                    // `multiple.0.0` in `let multiple = Some((&*q, ..))`,
                    // isn't a loan of the place: no dot on a row its line
                    // doesn't cover.)
                }
                Fx::BorrowEnd | Fx::HoldEnd => {
                    let holder_side = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Release { holder: Some(h), .. } if h == name));
                    let lender_side = self.arrows_at(b.row).any(|a| matches!(a,
                        Arrow::Release { lender: Some(Lender::Column(l) | Lender::Deref(l)), .. } if l == name));
                    use crate::svg_generator::hover_messages as hm;
                    // A release appears on the holder only while the holder
                    // is live (After round B); a dead holder's loan end is
                    // the lender's reacquire.
                    let holder_live = before.is_some_and(has_value);
                    if holder_live && (holder_side || !lender_side && self.rap.is_ref()) {
                        let kinds = self.released_kinds(b.row, name, false);
                        let mutable = if kinds.len() == 1 { kinds.contains(&true) } else { matches!(self.rap, ResourceAccessPoint::MutRef(_)) };
                        events.push(if mutable { "mutable_die" } else { "static_die" });
                        lines.push(if mutable { hm::event_dot_mut_return(name) } else { hm::event_dot_static_return(name) });
                    }
                    if lender_side || !holder_side && !self.rap.is_ref() {
                        // The loan's kind: the borrow that made it (else what
                        // restricted the place just before).
                        let kinds = self.released_kinds(b.row, name, true);
                        let mutable = if kinds.len() == 1 { kinds.contains(&true) } else { before.is_some_and(|p| p.mutable) };
                        events.push(if mutable { "mutable_reacquire" } else { "static_reacquire" });
                        // D12: a loan whose holder is already dead ends here
                        // with no arrow from the holder; the dot says so,
                        // and when the holder was last used.
                        let dead_holder = self.arrows_at(b.row).find_map(|a| match a {
                            Arrow::Release { holder: Some(h), lender: Some(Lender::Column(l) | Lender::Deref(l)), .. }
                                if l == name && !holder_live_at(self.body, h, b.row)
                                    // (a loan taken and released on one row is drawn as an arrow)
                                    && !self.arrows_at(b.row).any(|a| matches!(a, Arrow::Borrow { lender: ln, holder: hh, .. } if hh == h && shown(ln).as_deref() == Some(name.as_str()))) => Some(h.clone()),
                            _ => None,
                        });
                        lines.push(if mutable { hm::event_dot_mut_reacquire(name, self.rap.holds_value()) }
                            else { hm::event_dot_static_reacquire(name, self.rap.holds_value()) });
                        // A holder with no column of its own (a call's
                        // argument): the row it was lent at.
                        let lent_at = |h: &str| self.body.model.arrows.iter().filter_map(|a| match a {
                            Arrow::Borrow { lender, holder, row, .. } if lender == name && holder == h && *row <= b.row => Some(*row),
                            _ => None,
                        }).max();
                        if let Some(h) = dead_holder.as_deref() {
                            if let Some(last) = holder_last_use(self.body, h, b.row) {
                                lines.push(format!("{n} is no longer borrowed: the borrow ended here (its holder {} was last used at L{last})", styled_name_html(h)));
                            } else if let Some(lent) = lent_at(h) {
                                lines.push(format!("{n} is no longer borrowed: the borrow ended here (it was lent to {} at L{lent})", styled_name_html(h)));
                            }
                        }
                    }
                }
                Fx::Repoint => { events.push("acquire"); lines.push(format!("{n} is given another reference")); }
                Fx::Drop if !reassigned || moved_here => {}
                Fx::Drop => { events.push("owner_drop_at_reassign"); lines.push(format!("{n}'s {res} is dropped")); }
                Fx::ScopeEnd | Fx::StorageDead => {}
                Fx::TempDrop => { events.push("temporary_drop"); lines.push("The temporary value is dropped here".to_owned()); }
            }
        }
        // A scope end is stated only on a fact (ScopeEnd, StorageDead) or
        // a function exit: a cell that merely stops being observed on a leg
        // (a `Lifetime` boundary) is not proof that the place's scope ends.
        let _ = starts;
        // (D9) A drop where the place keeps no value afterwards is where
        // its scope ends: drop elaboration put it there.
        // A function exit or ScopeEnd on a leg that goes on past it (a
        // parameter's end at an early `return` the model puts on the
        // trunk) isn't this leg's scope end: not stated here (a gap: the
        // model has no leg for it).
        let early_exit = continues && (b.structure == "fn_exit" || b.effects.contains(&Fx::ScopeEnd))
            && !b.effects.contains(&Fx::StorageDead)
            || leaves_undivided;
        // A `break` or `continue` out of a loop or block the place isn't
        // declared in ends the leg's path, not the place's scope: the place
        // lives on where the loop or block goes on.
        let breaks_past_decl = breaks_only(self.body, b.row)
            && self.place.local.and_then(|l| self.body.decl_lines.get(&l)).is_some_and(|decl| self.body.exit_scopes.get(&b.row)
                .is_some_and(|scopes| !scopes.is_empty() && scopes.iter().all(|&(lo, hi)| *decl < lo || *decl > hi)));
        let path_end_only = b.structure == "fn_exit" && b.effects.is_empty() && breaks_past_decl;
        let ends = !early_exit && !path_end_only && (b.structure == "fn_exit" || b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead))
            || b.effects.contains(&Fx::Drop) && !reassigned);
        if ends && !events.iter().any(|e| *e == "owner_drop_at_reassign") {
            // "Its resource is dropped" only where the place surely holds
            // its value up to here: a drop flag's maybe-drop is not stated.
            let dropped = b.effects.contains(&Fx::Drop) && !moved_here && before.is_some_and(|p| p.init == "own" && !p.partial);
            events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });
            let base = if self.rap.is_ref() {
                crate::svg_generator::hover_messages::event_dot_ref_go_out_of_scope(name)
            } else {
                crate::svg_generator::hover_messages::event_dot_owner_go_out_of_scope(name)
            };
            // A value that needs drop and isn't dropped here was moved out
            // (drop elaboration emits a Drop fact whenever one runs).
            let needs_drop = !self.rap.is_ref() && !self.rap.holds_value();
            lines.push(if dropped { format!("{base}. Its {res} is dropped.") }
                else if needs_drop && before.is_some_and(|p| p.init == "moved") { format!("{base}. No resource is dropped.") } else { base });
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
        // D10: everything on this dot is the exit path's: conditioned on
        // it, with the exit path's drop stated (every drop stated).
        if let Some(cond) = &exit_cond {
            for line in &mut lines {
                let lower = line.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    .then(|| line[..1].to_ascii_lowercase() + &line[1..]);
                *line = format!("{cond}, {}", lower.unwrap_or_else(|| line.clone()));
            }
            if b.effects.contains(&Fx::Drop) && !moved_here && before.is_some_and(|p| p.init == "own" && !p.partial) {
                // A field of it moved out on the same row: the rest is dropped.
                let part_moved = self.body.model.places.iter().any(|(other, place)| other.starts_with(&format!("{name}."))
                    && place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Move)));
                events.push("exit_path_drop");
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
        (events, lines)
    }
}

/// Whether every way out written on `row` leaves the code from `row` back
/// to `from`: a `return` or `?` leaves the function, a `break` or
/// `continue` the loop or block it names, which must start at or before
/// `from`. (A row with no written exit is a diverging call's: it leaves.)
fn leaves_past(body: &SingleBody, row: usize, from: usize) -> bool {
    let breaks = body.exit_scopes.get(&row).map_or(&[][..], Vec::as_slice);
    let leaves_fn = body.exits.get(&row).is_some_and(|e| e.iter().any(|e| matches!(e, Exit::Return | Exit::Try)));
    // (a row with both kinds leaves past `from` only if each does)
    breaks.iter().all(|&(lo, _)| lo <= from) && (leaves_fn || !breaks.is_empty() || body.exits.get(&row).is_none_or(|e| e.is_empty()))
}

/// Whether the ways out written on `row` are all `break`s or `continue`s
/// (none leaves the function).
fn breaks_only(body: &SingleBody, row: usize) -> bool {
    body.exits.get(&row).is_some_and(|exits| !exits.is_empty()
        && exits.iter().all(|e| matches!(e, Exit::BreakLoop | Exit::BreakBlock | Exit::Continue)))
}

fn arrow_row(arrow: &Arrow) -> usize {
    match arrow {
        Arrow::Move { row, .. } | Arrow::Copy { row, .. } | Arrow::Borrow { row, .. } | Arrow::Release { row, .. } | Arrow::Return { row, .. } => *row,
    }
}

/// Renders every column from its model. Returns the lowest painted y.
pub(super) fn render(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
) -> i64 {
    BODIES.with(|cell| render_with(&cell.borrow(), output, vd, layout, registry))
}

fn render_with(
    bodies: &[SingleBody],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
) -> i64 {
    // Source line -> display row (the first row showing it).
    let mut display: BTreeMap<usize, usize> = BTreeMap::new();
    for (row, line) in vd.row_lines.iter().enumerate() {
        if let Some(line) = line { display.entry(*line).or_insert(row); }
    }
    let y_of = |line: usize| display.get(&line).map(|&row| (row, get_y_axis_pos(row)));
    let mut bottom = 0i64;
    // Every dot drawn, by (function line, column) and y: arrows end on
    // dots (an arrow endpoint is a boundary of its place).
    let mut col_dots: BTreeMap<(usize, String, i64), Vec<i64>> = BTreeMap::new();
    let mut dot_ys: BTreeMap<(usize, String, i64, i64), i64> = BTreeMap::new();
    let mut col_lanes: BTreeMap<u64, BTreeSet<i64>> = BTreeMap::new();
    let mut dot_points: Vec<(i64, i64)> = Vec::new();
    // The column strokes drawn (centre lines), for the arrow pass's
    // clearance: slanted legs and vertical stretches.
    let mut strokes: Vec<((f64, f64), (f64, f64))> = Vec::new();
    // `fn_start_lines` are rows after the layout's inserted blank rows;
    // the models know source lines.
    let source_line = |row: usize| vd.row_lines.get(row).copied().flatten().unwrap_or(row);
    // Column x by (function line, name), for arrows.
    let mut columns: BTreeMap<(usize, String), (u64, f64)> = BTreeMap::new();
    for (&hash, timeline) in &vd.timelines {
        if timeline.resource_access_point.is_fn() { continue; }
        let (Some(data), Some(&fn_line)) = (layout.get(&hash), vd.fn_start_lines.get(&hash)) else { continue };
        columns.insert((source_line(fn_line), timeline.resource_access_point.name().clone()), (hash, data.x_val as f64));
    }
    for (&hash, timeline) in &vd.timelines {
        let rap = &timeline.resource_access_point;
        if rap.is_fn() { continue; }
        let (Some(data), Some(&fn_row)) = (layout.get(&hash), vd.fn_start_lines.get(&hash)) else { continue };
        let fn_line = source_line(fn_row);
        let debug = std::env::var_os("RV3_SINGLE_DEBUG").is_some();
        let Some(body) = bodies.iter().find(|b| b.fn_line == fn_line) else {
            if debug { eprintln!("RV3_SINGLE_DEBUG no body for {} at fn line {fn_line}; bodies {:?}", rap.name(), bodies.iter().map(|b| b.fn_line).collect::<Vec<_>>()); }
            continue;
        };
        // The column's place by MIR local: of the bindings with its name,
        // the one whose rows its history shares most (same-name bindings
        // are separate places, D10's precondition).
        let lines: BTreeSet<usize> = timeline.history.iter().map(|(row, _)| source_line(*row)).collect();
        let by_local: Vec<&crate::facts::draw_model::PlaceModel> = body.model.places_by_local.values().filter(|p| p.name == *rap.name()).collect();
        let place = if by_local.len() > 1 {
            by_local.iter().copied().max_by_key(|p| {
                let rows: BTreeSet<usize> = p.boundaries.iter().filter(|b| !b.effects.is_empty()).map(|b| b.row)
                    .chain(p.legs.values().flatten().filter(|iv| has_value(&iv.state)).map(|iv| iv.from)).collect();
                (rows.intersection(&lines).count(), std::cmp::Reverse(rows.len()))
            })
        } else { by_local.first().copied().or_else(|| body.model.places.get(rap.name())) };
        let Some(place) = place else {
            if debug { eprintln!("RV3_SINGLE_DEBUG no place {} in fn line {fn_line}; places {:?}", rap.name(), body.model.places.keys().collect::<Vec<_>>()); }
            continue;
        };
        if std::env::var("RV3_SINGLE_DUMP").is_ok_and(|n| n == "*" || n == *rap.name()) {
            eprintln!("RV3_SINGLE_DUMP {} fn {fn_line} branches {:?} loops {:?} joins {:?}\n{}", rap.name(), body.branches, body.loop_heads,
                body.join_states.iter().filter(|((n, _), _)| n == rap.name()).collect::<Vec<_>>(),
                serde_json::to_string(place).unwrap_or_default());
        }
        let ctx = Ctx { body, source: &vd.source_lines, rap, place };
        let part_moved_out = |b: &ModelBoundary| ctx.part_moved_out(b).is_some();
        let x0 = data.x_val as f64;
        // This place's forked branches: those whose join row it forks at.
        // A branch forks this place only where an effect (not just the end
        // of a reference's liveness on an arm that leaves) acts on it
        // inside the branch: m167's undivided columns, After round B.
        // (A part of it moved out, a fact on a field that changes the
        // place itself, `Some(s) =>`, acts on it too, where another arm
        // of the branch is observed: the arms' states differ.)
        let arms_seen = |key: &String| place.legs.keys().flat_map(|leg| leg_arms(leg)).filter(|(b, _)| b == key)
            .map(|(_, i)| i).collect::<BTreeSet<usize>>().len();
        // (And only where the arms' rows lie between the fork and the join,
        // so each arm has its rows to be drawn on.)
        let arms_within = |key: &String| body.branches.get(key).is_some_and(|&(fork, join)| fork.zip(join).is_some_and(|(f, j)| f < j
            && place.legs.iter().filter(|(leg, _)| leg_arms(leg).iter().any(|(b, _)| b == key))
                .all(|(_, ivs)| ivs.iter().all(|iv| iv.from >= f && iv.to <= j))));
        // (A scope end on the branch's join row, where its arms end, is
        // the enclosing block's: not an effect inside the branch.)
        let join_scope_end = |key: &String, b: &ModelBoundary| !b.effects.is_empty()
            && b.effects.iter().all(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead))
            && body.branches.get(key).is_some_and(|&(_, join)| join == Some(b.row));
        let acts_in = |key: &String| place.boundaries.iter().any(|b| (!b.effects.is_empty() && !join_scope_end(key, b) || part_moved_out(b) && arms_seen(key) > 1 && arms_within(key))
            && !matches!(b.structure, "fork" | "join")
            && leg_arms(&b.leg).iter().any(|(branch, _)| branch == key));
        // A branch whose arms observe rows after its fork (a `match` in a
        // `let`, whose model join is the `let` row) isn't on one row.
        // Every arm does; an arm that leaves on the fork row (`if c {
        // break 'blk s; }`) makes it a one-row conditional.
        let arms_after = |key: &String, fork: Option<usize>| {
            let arms: BTreeSet<usize> = place.legs.keys().flat_map(|leg| leg_arms(leg)).filter(|(b, _)| b == key).map(|(_, i)| i).collect();
            !arms.is_empty() && arms.iter().all(|i| place.legs.iter().any(|(leg, ivs)| leg_arms(leg).contains(&(key.clone(), *i))
                && ivs.iter().any(|iv| fork.is_some_and(|f| iv.from > f))))
        };
        // A branch whose other arms all leave (a `?`'s early return, an
        // `if` whose body breaks) has one path that goes on: where only that
        // arm acts on the place (or a leaving arm only on its exit path,
        // D10), the place's line is that path and it isn't divided there.
        // (An arm leaves the branch only through an exit out of it: a
        // `break` out of a loop inside the arm, `saved = loop { break
        // input; }`, goes on to the join.)
        let leaving_arm = |key: &String, i: usize| place.boundaries.iter()
            .any(|b| b.structure == "fn_exit" && leg_arms(&b.leg).last() == Some(&(key.clone(), i))
                && body.branches.get(key).is_some_and(|&(fork, _)| fork.is_some_and(|fork| leaves_past(body, b.row, fork))));
        let one_path = |key: &String| {
            let arms: BTreeSet<usize> = place.legs.keys().flat_map(|leg| leg_arms(leg)).filter(|(b, _)| b == key).map(|(_, i)| i).collect();
            let going_on: Vec<usize> = arms.iter().copied().filter(|i| !leaving_arm(key, *i)).collect();
            let [on] = going_on[..] else { return false };
            // (The going-on arm acts only after the leaving arms' rows: a
            // `match` whose first arm moves and whose last returns runs the
            // leaving arm's rows with the value still whole.)
            let left_by = place.boundaries.iter().filter(|b| b.structure == "fn_exit"
                && leg_arms(&b.leg).iter().any(|(br, i)| br == key && *i != on)).map(|b| b.row).max().unwrap_or(0);
            arms.len() > 1 && place.boundaries.iter()
                .filter(|b| (!b.effects.is_empty() || part_moved_out(b)) && !matches!(b.structure, "fork" | "join"))
                .all(|b| leg_arms(&b.leg).iter().find(|(br, _)| br == key).is_none_or(|(_, i)| *i == on && b.row >= left_by
                    // (a leaving arm's exit path, stated on its exit dot)
                    || place.boundaries.iter().any(|x| x.structure == "fn_exit" && x.leg == b.leg && x.row == b.row)
                        && b.effects.iter().all(|e| matches!(e, Fx::Drop | Fx::Move | Fx::ScopeEnd | Fx::StorageDead))))
        };
        // A place given its value in the arms (`let h = if c { A } else { B
        // };`): it has none where the branch starts, and two or more arms
        // give it one. It is divided there like a place that has a value
        // (the model's fork rule asks for one on entry): each arm's lane
        // starts where that arm gives it its value, and the lanes join.
        let deferred = |key: &String| body.branches.get(key).is_some_and(|&(fork, join)| fork.zip(join).is_some_and(|(f, j)| {
            let inits: BTreeSet<usize> = place.boundaries.iter().filter(|b| b.effects.contains(&Fx::Init) && b.row >= f && b.row <= j)
                .filter_map(|b| leg_arms(&b.leg).into_iter().find(|(br, _)| br == key).map(|(_, i)| i)).collect();
            let valued_before = place.legs.iter().filter(|(l, _)| !leg_arms(l).iter().any(|(b, _)| b == key))
                .flat_map(|(_, ivs)| ivs).any(|iv| iv.from <= f && iv.to > f && has_value(&iv.state));
            inits.len() >= 2 && !valued_before && body.join_states.get(&(rap.name().clone(), key.clone())).is_some_and(has_value)
        }));
        let forked: BTreeSet<&String> = body.branches.iter()
            .filter(|(key, _)| !body.loop_heads.contains_key(*key) && !one_path(key))
            // A conditional on one row (`if c { break 'blk s; }`) has no
            // rows to draw its arms on: the place isn't divided there.
            .filter(|(key, (fork, join))| (fork != join || arms_after(key, *fork)) && (place.arm_forks.contains(join) || deferred(key)) && acts_in(key)).map(|(key, _)| key).collect();
        // One lane per drawn leg (summed arm offsets collide: arm 1 of one
        // branch and arm 0 of it with arm 0 of a nested one both land 44
        // px out). The legs in label order: a nested arm right after the
        // arm it's in.
        let lanes: Vec<Vec<(String, usize)>> = {
            let mut legs: Vec<Vec<(String, usize)>> = place.legs.keys()
                .map(|leg| leg_arms(leg).into_iter().filter(|(branch, _)| forked.contains(branch)).collect::<Vec<_>>())
                .filter(|arms| !arms.is_empty()).collect();
            legs.sort();
            legs.dedup();
            legs
        };
        let x_of = |leg: &str| -> f64 {
            let arms: Vec<(String, usize)> = leg_arms(leg).into_iter().filter(|(branch, _)| forked.contains(branch)).collect();
            if arms.is_empty() { return x0; }
            match lanes.iter().position(|l| *l == arms) {
                Some(i) => x0 + (i as f64 + 1.0) * ARM_DX,
                None => arms.iter().map(|(_, index)| (*index as f64 + 1.0) * ARM_DX).sum::<f64>() + x0,
            }
        };
        col_lanes.entry(hash).or_default().extend((0..=lanes.len()).map(|i| (x0 + i as f64 * ARM_DX) as i64));
        let drawn_leg = |leg: &str| -> String {
            leg_arms(leg).into_iter().filter(|(branch, _)| forked.contains(branch))
                .map(|(b, i)| format!("{b}.{i}")).collect::<Vec<_>>().join("/")
        };
        // A forked branch whose other arms all leave (a `break`, a
        // `return`): past its join only the arm that goes on runs, so its
        // rows there are the line's, the leg the branch left (the model
        // keeps the arm in their label). By branch: that arm and the join.
        let sole_arm: BTreeMap<String, (usize, usize)> = forked.iter().filter_map(|key| {
            let (_, Some(join)) = body.branches.get(*key).copied()? else { return None };
            let arms: BTreeSet<usize> = place.legs.keys().flat_map(|leg| leg_arms(leg)).filter(|(b, _)| b == *key).map(|(_, i)| i).collect();
            let on: Vec<usize> = arms.iter().copied().filter(|i| !leaving_arm(key, *i)).collect();
            let [on] = on[..] else { return None };
            // (One arm observed, the others never run, `if true`: only where
            // the leg the branch left isn't observed past the join itself;
            // in a loop it can be another path, the loop's exit, while the
            // arm goes round again.)
            let parent_goes_on = || place.legs.keys().filter_map(|leg| leg.split('/').position(|c| c == format!("{key}.{on}"))
                    .map(|at| leg.split('/').take(at).collect::<Vec<_>>().join("/")))
                .any(|p| place.legs.get(&p).is_some_and(|ivs| ivs.iter().any(|iv| iv.to > join)));
            (arms.len() > 1 || !parent_goes_on()).then(|| ((*key).clone(), (on, join)))
        }).collect();
        // A leg's label at a row past such joins: without those arms.
        let relabel = |leg: &str, row: usize| -> String {
            leg.split('/').filter(|c| !c.is_empty() && !c.rsplit_once('.').is_some_and(|(b, i)| sole_arm.get(b)
                .is_some_and(|&(on, join)| i.parse() == Ok(on) && row > join))).collect::<Vec<_>>().join("/")
        };
        // Dots: every boundary the selection rule draws, and the
        // structural ones, merged per (drawn leg, row). A fork or join
        // dot sits on the leg the branch leaves.
        let mut at: BTreeMap<(String, usize), (Vec<&'static str>, Vec<String>, bool)> = BTreeMap::new();
        for b in &place.boundaries {
            if !b.selection.is_dot() && !matches!(b.structure, "fork" | "join" | "fn_entry" | "fn_exit" | "cleanup") { continue; }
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
                .or_else(|| (drawn_leg(&b.leg) == b.leg && place.boundaries.iter().any(|o| o.row < b.row && o.effects.contains(&Fx::Init)
                        && canon(&o.leg).iter().all(|x| canon(&b.leg).contains(x)))
                    ).then(|| path.iter().find(|iv| iv.from == b.row)).flatten())
                .map(|iv| &iv.state);
            // The place keeps a value on this leg past the row (a point
            // observed after it), not just at the row itself.
            let continues = path.iter().any(|iv| has_value(&iv.state) && iv.to > b.row);
            // A boundary on an arm the place isn't divided at, drawn on the
            // leg the branch leaves: when that arm leaves (a `break`, a
            // `return`) and the drawn leg keeps a value past the row on
            // another leg, the arm's scope end is the leaving path's, not
            // the drawn line's.
            let leaves_undivided = drawn_leg(&b.leg) != b.leg && !continues
                && place.boundaries.iter().any(|o| o.leg == b.leg && o.row == b.row && o.structure == "fn_exit")
                && place.legs.iter().any(|(l, ivs)| *l != b.leg && drawn_leg(l) == drawn_leg(&b.leg)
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
                || place.legs.iter().filter(|(l, _)| { let (c, own) = (canon(l), canon(&b.leg));
                        c.iter().all(|x| own.contains(x)) || own.iter().all(|x| c.contains(x)) })
                    .flat_map(|(_, ivs)| ivs).any(|iv| iv.from <= b.row && iv.to > b.row && has_value(&iv.state));
            let joined_own = b.structure == "join" && body.branches.iter().filter(|(_, (_, join))| *join == Some(b.row))
                .filter_map(|(key, _)| body.join_states.get(&(rap.name().clone(), key.clone())))
                .any(|p| p.init == "own" && !p.partial);
            let (events, lines) = ctx.dot(b, starts, before, continues, reassigned, joined_own, leaves_undivided);
            if events.is_empty() { continue; }
            let leg = if matches!(b.structure, "fork" | "join") {
                // The leg the forked branch at this row leaves.
                let key = forked.iter().find(|key| {
                    let (fork, join) = body.branches[**key];
                    if b.structure == "fork" { fork == Some(b.row) } else { join == Some(b.row) }
                });
                match key {
                    Some(key) => place.legs.keys().map(|l| drawn_leg(l))
                        .find_map(|l| l.rsplit_once('/').filter(|(_, last)| last.starts_with(&format!("{key}."))).map(|(p, _)| p.to_owned())
                            .or_else(|| l.starts_with(&format!("{key}.")).then(String::new)))
                        .unwrap_or_default(),
                    None => continue,
                }
            } else { drawn_leg(&relabel(&b.leg, b.row)) };
            let entry = at.entry((leg, b.row)).or_default();
            for e in events { if !entry.0.contains(&e) { entry.0.push(e); } }
            for l in lines { if !entry.1.contains(&l) { entry.1.push(l); } }
            entry.2 |= b.effects.contains(&Fx::Drop) && !place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Move)) && before.is_some_and(|p| p.init == "own" && !p.partial);
        }
        // The join of a branch whose arms give the place its value: where
        // the lanes meet, the place holds the value the arm that ran gave
        // it (the model has no join boundary for a place it doesn't divide).
        for key in forked.iter().filter(|key| !place.arm_forks.contains(&body.branches[**key].1) && deferred(key)) {
            let Some(join) = body.branches[*key].1 else { continue };
            let leaves = place.legs.keys().map(|l| drawn_leg(l))
                .find_map(|l| l.rsplit_once('/').filter(|(_, last)| last.starts_with(&format!("{key}."))).map(|(p, _)| p.to_owned())
                    .or_else(|| l.starts_with(&format!("{key}.")).then(String::new)))
                .unwrap_or_default();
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
            if !entry.0.contains(&"branch_join") { entry.0.push("branch_join"); }
            if !entry.1.contains(&line) { entry.1.push(line); }
        }
        // Strokes, by construction between two anchors of one drawn leg:
        // its dots, and for an arm the fork it leaves and the join it
        // reaches (drawn as the slanted ends). Between two anchors the
        // stroke takes the model's state, split where the state changes;
        // a stretch before the first anchor or after the last is left
        // undrawn and counted as a hole.
        let mut by_leg: BTreeMap<String, Vec<Interval<Permission>>> = BTreeMap::new();
        // Intervals merged into a drawn leg from an arm the place isn't
        // divided at, by drawn leg: they describe that arm's rows only.
        let mut merged: BTreeMap<String, Vec<Interval<Permission>>> = BTreeMap::new();
        // (For a `for` loop's head, the range runs to the loop's last line
        // and names the head and its arm that runs the body.)
        let mut arm_ranges: BTreeMap<String, Vec<(usize, usize, Option<(String, usize)>)>> = BTreeMap::new();
        // Each merged interval's own leg, by drawn leg (for the sibling-rows
        // rule below).
        let mut merged_src: BTreeMap<String, Vec<(String, Interval<Permission>)>> = BTreeMap::new();
        // Of those, the ones from an arm that leaves (a `break`, a `return`).
        let mut leaving: BTreeMap<String, Vec<Interval<Permission>>> = BTreeMap::new();
        // Points observed on a row where their own leg has an effect: the
        // row is on that path (a spanning interval of another path may
        // only jump over it).
        let mut evidenced: BTreeMap<String, Vec<Interval<Permission>>> = BTreeMap::new();
        // A reference observed dead and later live on the same drawn leg,
        // with no new value in between, is dead there on another path only
        // (liveness doesn't come back on one path): on the drawn line, the
        // path that goes on, it is live.
        let new_values: Vec<usize> = place.boundaries.iter().filter(|b| b.effects.iter().any(|e| matches!(e, Fx::Init | Fx::Repoint))).map(|b| b.row).collect();
        let live_later: BTreeMap<String, Vec<usize>> = place.legs.iter().fold(BTreeMap::new(), |mut acc, (leg, ivs)| {
            acc.entry(drawn_leg(leg)).or_insert_with(Vec::new).extend(ivs.iter().filter(|iv| iv.state.reference_live == Some(true)).map(|iv| iv.from));
            acc
        });
        let live_on_line = |drawn: &String, iv: &Interval<Permission>| iv.state.reference_live == Some(false)
            && live_later.get(drawn).is_some_and(|rows| rows.iter().any(|&r| r > iv.from && !new_values.iter().any(|&n| n > iv.from && n <= r)));
        // (and an interval of a branch's only going-on arm past its join is
        // the leg the branch left's, `relabel`)
        let mut legs: BTreeMap<String, Vec<Interval<Permission>>> = BTreeMap::new();
        for (leg, ivs) in &place.legs {
            let mut joins: Vec<usize> = leg_arms(leg).iter().filter_map(|(b, i)| sole_arm.get(b).filter(|(on, _)| on == i).map(|&(_, j)| j)).collect();
            joins.sort_unstable();
            for iv in ivs {
                let mut iv = iv.clone();
                if live_on_line(&drawn_leg(leg), &iv) { iv.state.reference_live = Some(true); }
                let mut from = iv.from;
                for &j in &joins {
                    if iv.to <= j { break; }
                    if from < j {
                        legs.entry(relabel(leg, from)).or_default().push(Interval { from, to: j, state: iv.state.clone() });
                        from = j;
                    }
                }
                // (a point on a join row stays the arm's)
                legs.entry(relabel(leg, if iv.to > from { from + 1 } else { from })).or_default().push(Interval { from, to: iv.to, state: iv.state });
            }
            legs.entry(leg.clone()).or_default();
        }
        for (leg, intervals) in &legs {
            let drawn = drawn_leg(leg);
            let effect_rows: BTreeSet<usize> = place.boundaries.iter().filter(|b| b.leg == *leg && !b.effects.is_empty()).map(|b| b.row).collect();
            // (the last point at each such row: the state the effect leaves)
            evidenced.entry(drawn.clone()).or_default().extend(effect_rows.iter()
                .filter_map(|row| intervals.iter().filter(|iv| iv.from == *row).last().cloned()));
            let mut intervals = intervals.clone();
            if drawn != *leg {
                // An undivided arm that leaves (its exit row) says nothing
                // past the exit on the line that goes on.
                // (The exit is its innermost arm's: where that arm is the
                // drawn leg's own, a forked arm undivided only at an outer
                // branch, `for`'s `next()`, the drawn lane is the leaving
                // path, drawn up to its exit.)
                let own_exit = !drawn.is_empty() && leg.rsplit('/').next() == drawn.rsplit('/').next();
                // (An arm observed past its exit row, itself or an arm nested
                // in it, goes on there: the exit is one of its paths', D10.
                // And an exit past which nothing on the drawn leg goes on,
                // the function's end, leaves no line to keep clear.)
                let exit = place.boundaries.iter().filter(|b| b.leg == *leg && b.structure == "fn_exit").map(|b| b.row).min();
                let nested = |l: &String| l == leg || l.starts_with(&format!("{leg}/"));
                let goes_on = |exit: usize| place.legs.iter().filter(|(l, _)| nested(l)).flat_map(|(_, ivs)| ivs).any(|iv| iv.to > exit);
                let others_go_on = |exit: usize| place.legs.iter().filter(|(l, _)| !nested(l) && drawn_leg(l) == drawn)
                    .flat_map(|(_, ivs)| ivs).any(|iv| iv.to > exit && has_value(&iv.state));
                if let Some(exit) = exit.filter(|&exit| !goes_on(exit)) {
                    for iv in &mut intervals { iv.to = iv.to.min(exit.max(iv.from)); }
                    if !own_exit && others_go_on(exit) { leaving.entry(drawn.clone()).or_default().extend(intervals.iter().cloned()); }
                }
                merged.entry(drawn.clone()).or_default().extend(intervals.iter().cloned());
                merged_src.entry(drawn.clone()).or_default().extend(intervals.iter().map(|iv| (leg.clone(), iv.clone())));
                // The rows of each undivided branch this arm is on: there
                // the arms' observations own the rows (cover map, E5).
                if intervals.iter().any(|iv| has_value(&iv.state)) {
                    for (branch, _) in leg_arms(leg).into_iter().filter(|(b, _)| !forked.contains(b)) {
                        // (A `for` loop's body runs to the loop's last line,
                        // where its back edge is.)
                        let head = body.loop_heads.get(&branch).copied();
                        if let Some((Some(f), j)) = body.branches.get(&branch).copied() {
                            let Some(j) = head.map(|(end, _)| end.max(j.unwrap_or(end))).or(j) else { continue };
                            let range = (f, j, head.map(|(_, body_arm)| (branch.clone(), body_arm)));
                            if f < j && !arm_ranges.get(&drawn).is_some_and(|r| r.contains(&range)) { arm_ranges.entry(drawn.clone()).or_default().push(range); }
                        }
                    }
                }
            }
            by_leg.entry(drawn).or_default().extend(intervals);
        }
        // From a join on, the leg the branch leaves shows the join cell
        // (the merged state), unless the leg is observed at that row.
        for (leg, _) in place.legs.iter() {
            for (branch, _) in leg_arms(leg) {
                let Some((_, Some(join))) = body.branches.get(&branch).copied() else { continue };
                let Some(state) = body.join_states.get(&(rap.name().clone(), branch.clone())) else { continue };
                let drawn = drawn_leg(leg);
                // (The leg the branch leaves: the arms before its own, not
                // the arms nested in it, such as a `?` inside an `if` arm.)
                let parent = drawn.split('/').take_while(|c| !c.starts_with(&format!("{branch}."))).collect::<Vec<_>>().join("/");
                let target = by_leg.entry(parent.clone()).or_default();
                if !target.iter().any(|iv| iv.from == join) {
                    let cell = Interval { from: join, to: join, state: state.clone() };
                    target.push(cell.clone());
                    // (A branch inside an arm the place isn't divided at,
                    // such as a `for` loop's body: its join cell is that
                    // arm's, not the line's past the arm.)
                    let own_parent = leg.split('/').take_while(|c| !c.starts_with(&format!("{branch}."))).collect::<Vec<_>>().join("/");
                    if own_parent != parent {
                        merged.entry(parent.clone()).or_default().push(cell.clone());
                        merged_src.entry(parent).or_default().push((own_parent, cell));
                    }
                }
            }
        }
        let regions: Vec<(String, usize, usize)> = by_leg.keys().filter_map(|leg| {
            let (branch, _) = leg_arms(leg).pop()?;
            let parent = leg.rsplit_once('/').map_or(String::new(), |(p, _)| p.to_owned());
            let (Some(fork), Some(join)) = body.branches.get(&branch).copied()? else { return None };
            Some((parent, fork, join))
        }).collect();
        let mut trunk_runs: Vec<(usize, i64, usize, i64, State)> = Vec::new();
        // The rows each drawn leg's strokes cover, for the inactive arm
        // segments below.
        let mut drawn_spans: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        let all_legs = by_leg.clone();
        for (leg, mut intervals) in by_leg {
            intervals.sort_by_key(|iv| (iv.from, iv.to));
            let x = x_of(&leg);
            let arm = leg_arms(&leg).pop().and_then(|(branch, _)| body.branches.get(&branch).copied());
            let mut anchors: BTreeSet<usize> = at.keys().filter(|(l, _)| *l == leg).map(|(_, row)| *row).collect();
            if let Some((fork, join)) = arm {
                anchors.extend(fork);
                anchors.extend(join);
            }
            // The state after `row` on this drawn leg. An interval merged in
            // from an undivided arm counts only while that arm is still
            // observed past the row: an arm that leaves (a `break`, a
            // `return`) doesn't carry its state onto the line that goes on,
            // which continues with the leg's own points (and the joined
            // cell ssC1 puts at the join row).
            let arm_only = merged.get(&leg).cloned().unwrap_or_default();
            let ranges = arm_ranges.get(&leg).cloned().unwrap_or_default();
            // Sibling rows for undivided arms: an arm of a branch the place
            // isn't divided at doesn't run the rows a sibling arm runs (its
            // own observations there, not rows carried to it), whatever
            // span its observations claim; there the sibling's state is
            // the line's.
            let sources = merged_src.get(&leg).cloned().unwrap_or_default();
            let sibling_spans = |src: &str| -> Vec<(usize, usize)> {
                leg_arms(src).into_iter().filter(|(b, _)| !forked.contains(b)).filter_map(|(b, i)| {
                    let (Some(f), Some(j)) = body.branches.get(&b).copied()? else { return None };
                    Some(place.legs.iter().filter(|(l2, _)| leg_arms(l2).iter().any(|(b2, k)| *b2 == b && *k != i)).filter_map(move |(l2, ivs)| {
                        let carried: BTreeSet<usize> = place.carried.get(l2).map(|c| c.iter().map(|c| c.row).collect()).unwrap_or_default();
                        let rows: Vec<usize> = ivs.iter().flat_map(|iv| [iv.from, iv.to]).filter(|r| *r > f && *r < j && !carried.contains(r)).collect();
                        Some((*rows.iter().min()?, *rows.iter().max()?))
                    }).collect::<Vec<_>>())
                }).flatten().collect()
            };
            let foreign = |iv: &Interval<Permission>, row: usize| sources.iter().find(|(_, s)| s == iv)
                .is_some_and(|(src, _)| sibling_spans(src).iter().any(|&(lo, hi)| iv.from < lo && lo <= row && row < hi));
            let arm_leaves = leaving.get(&leg).cloned().unwrap_or_default();
            let on_path = evidenced.get(&leg).cloned().unwrap_or_default();
            // The place is on another (child) drawn leg past `row`: an arm
            // of a branch the leg is divided at that doesn't come back here
            // at once (no join, or an arm that goes on past its join).
            let elsewhere = |row: usize| all_legs.iter().any(|(l, ivs)| *l != leg
                && (leg.is_empty() || l.starts_with(&format!("{leg}/")))
                && ivs.iter().any(|iv| iv.from <= row && row < iv.to && has_value(&iv.state)));
            // The join cell of a branch this leg leaves that joins at `row`.
            let join_cell = |row: usize| body.branches.iter()
                .filter(|(key, (_, join))| *join == Some(row) && !leg_arms(&leg).iter().any(|(b, _)| b == *key))
                .find_map(|(key, _)| body.join_states.get(&(rap.name().clone(), key.clone())).cloned());
            // A field whose struct is given a whole new value on a row
            // holds its part of it after that row (`p = P { name: … }`).
            let parent_inits: BTreeSet<usize> = rap.name().rsplit_once('.')
                .and_then(|(parent, _)| body.model.places.get(parent))
                .map(|parent| parent.boundaries.iter().filter(|b| b.effects.contains(&Fx::Init) && drawn_leg(&b.leg) == leg).map(|b| b.row).collect())
                .unwrap_or_default();
            let state_at = |row: usize| {
                if parent_inits.contains(&row) {
                    return Some(Permission { init: "own", partial: false, shared: false, mutable: false, reference_live: None });
                }
                // An arm's point at `row` counts for the line after it,
                // unless that arm leaves there.
                let cands: Vec<&Interval<Permission>> = intervals.iter()
                    .filter(|iv| iv.from <= row && (!arm_only.contains(iv) || iv.to > row || iv.to == row && !arm_leaves.contains(iv)))
                    // An observation that ended by `row` doesn't go on while
                    // the place is on one of the leg's arms.
                    .filter(|iv| iv.to > row || !elsewhere(row)).collect();
                let cands: Vec<&Interval<Permission>> = cands.into_iter().filter(|iv| !foreign(iv, row)).collect();
                // An observation inside a `for` loop's body (on its head's
                // arm that runs the body) says nothing past the loop's last
                // line.
                let cands: Vec<&Interval<Permission>> = cands.into_iter().filter(|iv| !sources.iter().any(|(src, s)| s == *iv
                    && leg_arms(src).iter().any(|(b, i)| body.loop_heads.get(b).is_some_and(|&(end, body_arm)| *i == body_arm && end <= row)))).collect();
                // Cover map: inside an undivided branch, where an arm's
                // observation goes on past the row, the leg the branch left
                // isn't drawn over the arm's rows from before the fork (its
                // own observations inside, a guard's code, still count).
                // (In a `for` loop's rows the line is its body's path up to
                // the loop's last line, where the back edge is: the
                // observations of a path through its head's other arm, or
                // around the loop, the exit path, aren't drawn there.)
                let fork_in = ranges.iter().filter(|(f, j, _)| *f <= row && row < *j).max_by_key(|(f, _, _)| *f);
                let in_body = |iv: &Interval<Permission>, head: &(String, usize)| sources.iter()
                    .any(|(src, s)| s == iv && leg_arms(src).iter().any(|(b, i)| *b == head.0 && *i == head.1));
                let cands: Vec<&Interval<Permission>> = match fork_in {
                    Some((f, _, Some(head))) if cands.iter().any(|iv| in_body(iv, head)) =>
                        cands.into_iter().filter(|iv| in_body(iv, head) || iv.from > *f).collect(),
                    Some((f, _, None)) if cands.iter().any(|iv| arm_only.contains(iv) && iv.to > row) =>
                        cands.into_iter().filter(|iv| arm_only.contains(iv) || iv.from > *f).collect(),
                    _ => cands,
                };
                // (Where the body's own observations end before the loop's
                // last line, its last state holds up to there: no MIR of the
                // body runs in between.)
                let in_loop_body = matches!(fork_in, Some((_, _, Some(_)))) && cands.iter().any(|iv| arm_only.contains(iv));
                // D11: where the observations covering the row disagree, the
                // model's live leg decides (the renderer doesn't rank legs).
                let going_on: Vec<&Permission> = cands.iter().filter(|iv| iv.to > row).map(|iv| &iv.state).collect();
                if going_on.windows(2).any(|w| w[0] != w[1]) {
                    if let Some(live) = place.live.get(&row).filter(|live| drawn_leg(&live.leg) == leg) {
                        return live.state.clone();
                    }
                }
                // Where nothing observed goes on past a join row, the line
                // after it shows the join cell (the merged state), not a
                // point observed within the row.
                if !cands.iter().any(|iv| iv.to > row) && !elsewhere(row) {
                    if let Some(cell) = join_cell(row) { return Some(cell); }
                    // The last point of an effect on this row, on its own
                    // path: the state that effect leaves.
                    if let Some(point) = cands.iter().filter(|iv| iv.from == row && on_path.contains(iv)).last() {
                        return Some(point.state.clone());
                    }
                    // Only other points within the row: the state after it is
                    // the next one observed (the stroke needs it to reach there).
                    if let Some(next) = intervals.iter().filter(|iv| iv.from > row && !arm_leaves.contains(iv) && !in_loop_body).min_by_key(|iv| iv.from) {
                        return Some(next.state.clone());
                    }
                }
                // An observation that ended before `row` only where nothing
                // reaches it.
                // An arm's point at `row` yields to a line that goes on past it.
                // Paths of an undivided arm that disagree past the row: the
                // line shows what holds on every path (a `maybe`, a partial
                // move, a loan on one path), as the borrow checker sees it.
                // (Two or more arms; the leg's own interval can be another
                // path, a loop's exit, that doesn't run this row.)
                let live: Vec<&&Interval<Permission>> = cands.iter().filter(|iv| iv.to > row && arm_only.contains(iv)).collect();
                if live.windows(2).any(|w| w[0].state != w[1].state) {
                    return live.iter().map(|iv| iv.state.clone()).reduce(merge_paths);
                }
                // (An arm's interval that goes on past the row counts as the
                // leg's own here: `arm_only` compares by value, and the leg's
                // own interval can equal an arm's, `drained` lent to `drain`
                // over a `for` loop.)
                cands.into_iter().max_by_key(|iv| (iv.to >= row, iv.to > row || !arm_only.contains(iv), iv.from, iv.to > row || !arm_only.contains(iv), iv.to))
                    .map(|iv| iv.state.clone())
            };
            let had_value_before = |row: usize| place.legs.values().flatten().any(|iv| iv.from < row && has_value(&iv.state));
            // A field's line starts where it gets its value, which its
            // struct's dot on that row states (`let user1 = User { … }`):
            // the field has no dot of its own there.
            if rap.name().contains('.') {
                let mut had = false;
                for iv in &intervals {
                    let has = has_value(&iv.state);
                    if has && !had && iv.to > iv.from { anchors.insert(iv.from); }
                    had = has;
                }
            }
            // A leg observed holding a value past its last dot (the dot of
            // its scope end sits on an arm the place isn't divided at, or
            // has nothing to say) runs to its last observed row.
            if let Some(end) = intervals.iter().filter(|iv| has_value(&iv.state)).map(|iv| iv.to).max() {
                if !anchors.is_empty() && anchors.iter().all(|a| *a < end) { anchors.insert(end); }
            }
            let anchors: Vec<usize> = anchors.into_iter().collect();
            // An arm entered at its fork (no sibling arm runs between the
            // fork and the arm's first observed row, as for an `if` arm)
            // holds its first observed cell from the fork on: the arm cell
            // at its entry.
            // The rows a sibling arm of this arm's branch runs (where the
            // model has a boundary on a leg through it): this arm doesn't
            // run them, whatever span its observations claim (an `if`'s
            // implicit `else` observed from before the fork to the join),
            // so it isn't drawn there (the inactive segments are).
            let sibling_rows: BTreeSet<usize> = leg_arms(&leg).pop().map(|(branch, index)| place.boundaries.iter()
                .filter(|b| !matches!(b.structure, "fork" | "join")
                    && leg_arms(&b.leg).iter().any(|(br, i)| *br == branch && *i != index))
                .map(|b| b.row).collect()).unwrap_or_default();
            let entry_fill: Option<(usize, usize, Permission)> = arm.and_then(|(fork, _)| {
                let fork = fork?;
                let first = intervals.iter().filter(|iv| iv.from > fork && has_value(&iv.state)).min_by_key(|iv| iv.from)?;
                // (Not a place the arm gives its value: its first point in
                // the arm has none.)
                if intervals.iter().filter(|iv| iv.from > fork).min_by_key(|iv| iv.from).is_some_and(|iv| !has_value(&iv.state)) { return None; }
                if intervals.iter().any(|iv| iv.from <= fork && iv.to > fork) { return None; }
                let (branch, index) = leg_arms(&leg).pop()?;
                // (Any leg through a sibling arm of the branch that the
                // model observes from the fork on: an `if`'s implicit
                // `else` has no rows of its own and doesn't run there.)
                let sibling_runs = place.legs.iter().any(|(l, ivs)|
                    leg_arms(l).iter().any(|(b, i)| *b == branch && *i != index)
                    && ivs.iter().any(|iv| iv.from >= fork && iv.from < first.from));
                (!sibling_runs).then(|| (fork, first.from, first.state.clone()))
            });
            for pair in anchors.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                // The parent leg doesn't run through an arm region of its own.
                if regions.iter().any(|(parent, fork, join)| *parent == leg && a >= *fork && b <= *join) { continue; }
                let mut cuts: Vec<usize> = vec![a];
                cuts.extend(intervals.iter().flat_map(|iv| [iv.from, iv.to]).filter(|&r| r > a && r < b));
                // (and at the last line of a `for` loop whose body the line
                // runs, where the body hands over to the loop's exit)
                cuts.extend(ranges.iter().filter(|(_, end, head)| head.is_some() && *end > a && *end < b).map(|(_, end, _)| *end));
                // (and where the model's live state on this leg changes, D11)
                cuts.extend((a + 1..b).filter(|r| place.live.get(r).is_some_and(|live| drawn_leg(&live.leg) == leg
                    && place.live.get(&(r - 1)).is_some_and(|prev| prev.state != live.state))));
                cuts.sort_unstable();
                cuts.dedup();
                cuts.push(b);
                for piece in cuts.windows(2) {
                    let (p, q) = (piece[0], piece[1]);
                    // Past its branch's join an arm's path is the leg the
                    // branch left: where that leg's own line covers the rows,
                    // the arm's lane isn't drawn there a second time.
                    if arm.is_some_and(|(_, join)| join.is_some_and(|j| p >= j)) {
                        let parent = leg.rsplit_once('/').map_or(String::new(), |(p, _)| p.to_owned());
                        // (only where both say the same: where they differ,
                        // a loop's back edge, the arm's own state stays)
                        if all_legs.get(&parent).is_some_and(|ivs| ivs.iter().any(|iv| iv.from <= p && iv.to >= q && has_value(&iv.state)
                            && intervals.iter().any(|own| own.from <= p && own.to >= q && own.state == iv.state))) { continue; }
                    }
                    // A line doesn't go on from a dot that ends its scope
                    // (unless the same dot gives it a new value).
                    if at.get(&(leg.clone(), p)).is_some_and(|(events, _, _)| events.iter().any(|e| e.ends_with("go_out_of_scope"))
                        && !events.iter().any(|e| matches!(*e, "acquire" | "copy" | "init_ref_param"))) { continue; }
                    // A dot that gives the place its value (a parameter's
                    // entry on the signature row, a binding) starts the
                    // line with the first state the leg observes after it.
                    let gives_value = at.get(&(leg.clone(), p)).is_some_and(|(events, _, _)|
                        events.iter().any(|e| matches!(*e, "acquire" | "copy" | "init_ref_param")));
                    let entering = entry_fill.as_ref().filter(|(fork, first, _)| *fork <= p && q <= *first).map(|(_, _, cell)| cell.clone());
                    let state = entering.clone().or_else(|| state_at(p))
                        .or_else(|| gives_value.then(|| intervals.iter().find(|iv| iv.from > p).map(|iv| iv.state.clone())).flatten());
                    if std::env::var("RV3_STATE_DEBUG").is_ok_and(|n| n == *rap.name()) {
                        eprintln!("RV3_STATE_DEBUG leg {leg:?} piece {p}-{q} entering {} state {:?} intervals {:?}", entering.is_some(), state,
                            intervals.iter().filter(|iv| iv.from <= q && iv.to >= p).map(|iv| (iv.from, iv.to, iv.state.init, iv.state.shared, iv.state.mutable)).collect::<Vec<_>>());
                    }
                    let Some(state) = state.filter(has_value) else { continue };
                    // Never through a row the model doesn't observe the place
                    // on this leg: some observation must cover the whole
                    // piece (a dot that gives the value starts one).
                    let covered = intervals.iter().any(|iv| iv.from <= p && iv.to >= q && has_value(&iv.state) && !arm_leaves.contains(iv))
                        || gives_value && intervals.iter().any(|iv| iv.from <= q && iv.to >= q && has_value(&iv.state))
                        // (or the leg's observations end at `p` and go on at
                        // `q` in the state drawn, with nothing observed
                        // between: no MIR of this path runs there, an `if`'s
                        // implicit `else` past the then-arm's rows)
                        || intervals.iter().any(|iv| iv.to == p && iv.state == state && !arm_leaves.contains(iv))
                            && intervals.iter().filter(|iv| iv.from == q).all(|iv| iv.state == state) && intervals.iter().any(|iv| iv.from == q)
                            && !intervals.iter().any(|iv| iv.from > p && iv.from < q);
                    // (and never through a range the model marks unobserved)
                    let unobserved = place.unobserved.iter().filter(|(l, _)| drawn_leg(l) == leg)
                        .flat_map(|(_, ranges)| ranges).any(|&(from, to)| from < q && p < to);
                    if (!covered || unobserved) && entering.is_none() { continue; }
                    if sibling_rows.iter().any(|&r| p < r && r < q || r == p && arm.is_some_and(|(fork, _)| fork != Some(p))) { continue; }
                    let state = &state;
                    let (Some((r1, y1)), Some((r2, y2))) = (y_of(p), y_of(q)) else { continue };
                    if y2 <= y1 { continue; }
                    // An arm's ends at its fork and join are slanted back to
                    // the leg it leaves.
                    let parent_x = x_of(leg.rsplit_once('/').map_or("", |(p, _)| p));
                    let x1 = if arm.is_some_and(|(fork, _)| fork == Some(p)) { parent_x } else { x };
                    let x2 = if arm.is_some_and(|(_, join)| join == Some(q)) { parent_x } else { x };
                    bottom = bottom.max(y2);
                    let shown_state = state_of(rap, state);
                    let kind = if leg.is_empty() { rv_attrs::LINE } else { rv_attrs::BRANCH_LINE };
                    // An arm's stroke is a branch line's `line` part, as the
                    // default draws it (the checks read arms by it).
                    // (Only where the stroke is one `<line>` carrying the
                    // attributes; a hollow or lent stroke's are on its group.)
                    let rv_in = |shown: &State, part: Option<&'static str>| {
                        let rv = Rv::new(kind).state(shown).var(rap.name()).rows(r1, r2);
                        match part { Some(part) => rv.part(part).attrs(), None => rv.attrs() }
                    };
                    let label = leg_arms(&leg).pop().and_then(|(branch, index)| body.arm_labels.get(&branch)?.get(index).cloned());
                    // An arm's slants into and out of its column take a third
                    // of a row at the fork and at the join; the column runs
                    // straight between them (and through each row's middle).
                    let half = (LINE_SPACE / 3) as i64;
                    let mut parts: Vec<(f64, i64, f64, i64, String, Permission)> = Vec::new();
                    let mut top = y1;
                    if x1 != x {
                        let title = label.as_deref().map_or_else(|| line_title(rap, state, had_value_before(p)), crate::svg_generator::hover_messages::state_arm_split);
                        parts.push((x1, y1, x, (y1 + half).min(y2), title, state.clone()));
                        top = (y1 + half).min(y2);
                    }
                    let bottom_y = if x2 != x { (y2 - half).max(top) } else { y2 };
                    if bottom_y > top { parts.push((x, top, x, bottom_y, line_title(rap, state, had_value_before(p)), state.clone())); }
                    if x2 != x {
                        // An arm's dot on its join row sits where this slant
                        // starts: the slant shows the state that dot leaves.
                        let out = at.contains_key(&(leg.clone(), q)).then(|| intervals.iter().filter(|iv| iv.from == q).last())
                            .flatten().map(|iv| iv.state.clone()).filter(has_value).unwrap_or_else(|| state.clone());
                        let title = match label.as_deref() {
                            // (with the state the dot left, where it changed)
                            Some(label) if out != *state => format!("{} {}", crate::svg_generator::hover_messages::state_arm_join(label), line_title(rap, &out, true)),
                            Some(label) => crate::svg_generator::hover_messages::state_arm_join(label),
                            None => line_title(rap, &out, had_value_before(q)),
                        };
                        parts.push((x, bottom_y, x2, y2, title, out));
                    }
                    for (x1, y1, x2, y2, title, part_state) in parts {
                        let shown_part = state_of(rap, &part_state);
                        strokes.push(((x1, y1 as f64), (x2, y2 as f64)));
                        let mut line = VerticalLineData {
                            line_class: String::new(), hash, x1, x2, y1, y2,
                            title, opacity: 1.0, dasharray: "none".to_owned(),
                            rv: format!(" data-rv-leg=\"{leg}\"{}", rv_in(&shown_part, None)),
                        };
                        if leg.is_empty() {
                            append_line(&shown_part, &mut line, rap, data, output, registry);
                        } else {
                            append_arm_line(&shown_part, &mut line, rap, data, output, registry, &leg, &|part| rv_in(&shown_part, part));
                        }
                    }
                    drawn_spans.entry(leg.clone()).or_default().push((p, q));
                    if leg.is_empty() && rap.is_ref() {
                        trunk_runs.push((r1, y1, r2, y2, shown_state.clone()));
                    }
                }
            }
        }
        // An arm with a dot on its fork row (a loan that ends on the switch
        // edge, ArmEntry) is entered in the state the place had at the
        // fork: the slant from the fork to the top of the arm's lane, where
        // that dot sits, when the arm's own strokes don't start there.
        let mut entry_slants: BTreeSet<String> = BTreeSet::new();
        for (leg, row) in at.keys() {
            let Some((branch, _)) = leg_arms(leg).pop() else { continue };
            let Some((Some(fork), _)) = body.branches.get(&branch).copied() else { continue };
            if fork != *row || drawn_spans.get(leg).is_some_and(|spans| spans.iter().any(|&(p, _)| p == fork)) { continue; }
            let parent = leg.rsplit_once('/').map_or(String::new(), |(p, _)| p.to_owned());
            let Some(entry) = all_legs.get(&parent).and_then(|ivs| ivs.iter().filter(|iv| iv.from <= fork && iv.to >= fork && has_value(&iv.state))
                .max_by_key(|iv| (iv.from, iv.to)).map(|iv| iv.state.clone())) else { continue };
            let Some((r1, y1)) = y_of(fork) else { continue };
            let (px, x) = (x_of(&parent), x_of(leg));
            let shown_state = state_of(rap, &entry);
            let label = body.arm_labels.get(&branch).and_then(|l| l.get(leg_arms(leg).last().map_or(0, |(_, i)| *i)).cloned());
            let title = label.as_deref().map_or_else(|| line_title(rap, &entry, place.legs.values().flatten().any(|iv| iv.from < fork && has_value(&iv.state))), crate::svg_generator::hover_messages::state_arm_split);
            let rv_of = |part: Option<&'static str>| {
                let rv = Rv::new(rv_attrs::BRANCH_LINE).state(&shown_state).var(rap.name()).rows(r1, r1);
                match part { Some(part) => rv.part(part).attrs(), None => rv.attrs() }
            };
            let y2 = y1 + LINE_SPACE / 3;
            strokes.push(((px, y1 as f64), (x, y2 as f64)));
            let mut line = VerticalLineData {
                line_class: String::new(), hash, x1: px, x2: x, y1, y2, title, opacity: 1.0, dasharray: "none".to_owned(),
                rv: format!(" data-rv-leg=\"{leg}\"{}", rv_of(None)),
            };
            append_arm_line(&shown_state, &mut line, rap, data, output, registry, leg, &rv_of);
            entry_slants.insert(leg.clone());
        }
        // A forked arm whose path leaves (`return`, `break`, `?`) ends at its
        // exit row. Where nothing is said there (a `break` the place lives
        // on past), a stop bar marks that this arm never reaches the join.
        let mut exits_at: BTreeMap<String, usize> = BTreeMap::new();
        for b in place.boundaries.iter().filter(|b| b.structure == "fn_exit") {
            let leg = drawn_leg(&b.leg);
            if leg.is_empty() || b.leg.rsplit('/').next() != leg.rsplit('/').next() { continue; }
            let exit = exits_at.entry(leg.clone()).or_insert(b.row);
            *exit = (*exit).min(b.row);
        }
        for (leg, &row) in &exits_at {
            if at.contains_key(&(leg.clone(), row)) { continue; }
            if !drawn_spans.get(leg).is_some_and(|spans| spans.iter().any(|&(_, q)| q == row)) { continue; }
            let Some((r, y)) = y_of(row) else { continue };
            let other = body.exits.get(&row).is_none_or(|e| e.is_empty());
            let title = crate::svg_generator::hover_messages::branch_never_reaches_merge(other);
            let entry = ensure_owner_entry(output, if data.is_struct_group { data.owner as i64 } else { -1 });
            let panel = if data.is_struct_group && data.is_member { &mut entry.1 } else { &mut entry.0 };
            panel.dots.push_str(&render_stop_bar(rap, hash, r, x_of(leg), y as f64, &title));
            bottom = bottom.max(y);
        }
        // The inactive stretches of each arm of a forked branch: between
        // the fork and the join, where the arm's own strokes don't run,
        // the arm's column is drawn dashed (the default's inactive arm
        // segment), in the state the place had at the fork (for a place
        // given its value in the arms, which has none there: past the arm's
        // own strokes, in the state the arm leaves it in).
        for key in &forked {
            let (Some(fork), Some(join)) = body.branches[*key] else { continue };
            let Some(parent) = all_legs.keys().find_map(|l| {
                let (b, _) = leg_arms(l).pop()?;
                (b == **key).then(|| l.rsplit_once('/').map_or(String::new(), |(p, _)| p.to_owned()))
            }) else { continue };
            let parent_x = x_of(&parent);
            let entry = all_legs.get(&parent).and_then(|ivs| ivs.iter().filter(|iv| iv.from <= fork)
                .max_by_key(|iv| (iv.from, iv.to)).map(|iv| iv.state.clone())).filter(has_value);
            if entry.is_none() && !deferred(key) { continue; }
            let labels = body.arm_labels.get(*key).cloned().unwrap_or_default();
            let arms = labels.len().max(all_legs.keys().filter_map(|l| leg_arms(l).pop().filter(|(b, _)| b == *key).map(|(_, i)| i + 1)).max().unwrap_or(0));
            for arm in 0..arms {
                let leg = if parent.is_empty() { format!("{key}.{arm}") } else { format!("{parent}/{key}.{arm}") };
                let x = x_of(&leg);
                let mut covered = drawn_spans.get(&leg).cloned().unwrap_or_default();
                covered.sort_unstable();
                let mut gaps = Vec::new();
                let mut at_row = fork;
                for (p, q) in covered.iter().copied().filter(|&(_, q)| q > fork) {
                    if p > at_row { gaps.push((at_row, p.min(join))); }
                    at_row = at_row.max(q);
                }
                if at_row < join { gaps.push((at_row, join)); }
                // (For a place given its value in the arms, an inactive
                // stretch starts where the arm gives it: before, it has none.)
                if deferred(key) {
                    let inits: Vec<usize> = place.boundaries.iter().filter(|b| b.effects.contains(&Fx::Init)
                        && leg_arms(&b.leg).contains(&((*key).clone(), arm))).map(|b| b.row).collect();
                    gaps = gaps.into_iter().flat_map(|(p, q)| {
                        let mut cuts: Vec<usize> = inits.iter().copied().filter(|&r| r > p && r < q).collect();
                        cuts.sort_unstable();
                        cuts.dedup();
                        let mut points = vec![p];
                        points.extend(cuts);
                        points.push(q);
                        points.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()
                    }).collect();
                }
                // (An arm that leaves never reaches the join: nothing is
                // drawn for it past its own last stroke; its line ends at
                // its last dot or at its exit's stop bar.)
                if exits_at.contains_key(&leg) {
                    if let Some(done) = covered.iter().map(|&(_, q)| q).filter(|&q| q > fork).max() {
                        gaps.retain(|&(from, _)| from < done);
                    }
                }
                let label = labels.get(arm).cloned().unwrap_or_default();
                for (p, q) in gaps {
                    let left = || all_legs.get(&leg).and_then(|ivs| ivs.iter().filter(|iv| iv.from <= p).max_by_key(|iv| (iv.from, iv.to)))
                        .map(|iv| iv.state.clone()).filter(has_value);
                    let Some(entry) = (if p == fork || !deferred(key) { entry.clone() } else { left() }) else { continue };
                    let gray = match state_of(rap, &entry) {
                        State::PartialPrivilege { .. } => State::PartialPrivilege { s: LineState::Gray },
                        _ => State::FullPrivilege { s: LineState::Gray },
                    };
                    let (Some((r1, y1)), Some((r2, y2))) = (y_of(p), y_of(q)) else { continue };
                    if y2 <= y1 { continue; }
                    // The other arms' code is underlined on hover where they
                    // draw strokes in this stretch.
                    let others = drawn_spans.iter().any(|(l, spans)| *l != leg
                        && leg_arms(l).iter().any(|(b, _)| b == *key)
                        && spans.iter().any(|&(a, b)| a < q && b > p));
                    let title = if label.is_empty() { line_title(rap, &entry, true) }
                        else if others { crate::svg_generator::hover_messages::state_inactive_arm(&label) }
                        else { crate::svg_generator::hover_messages::state_inactive_arm_unlit(&label) };
                    // Slanted in from the parent at the fork, out to it at
                    // the join, vertical on the arm's column between.
                    let half = (LINE_SPACE / 3).min((y2 - y1) / 2);
                    let top = if p == fork { y1 + half } else { y1 };
                    let low = if q == join { y2 - half } else { y2 };
                    let mut segments = Vec::new();
                    // (An arm entered on a dot of its own already has its
                    // entry slant, in the state it entered with.)
                    if p == fork && !entry_slants.contains(&leg) { segments.push((parent_x, y1, x, top)); }
                    if low > top { segments.push((x, top, x, low)); }
                    if q == join { segments.push((x, low, parent_x, y2)); }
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
                        append_arm_line(&gray, &mut line, rap, data, output, registry, &leg, &rv_of);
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
        for ((leg, row), (mut events, mut lines, drop)) in at {
            let x = x_of(&leg) as i64;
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
            // An arm's dot on its fork row sits at the top of the arm's lane
            // (the end of the slant from the fork), on its join row at the
            // bottom (where the slant to the join starts).
            let y = match leg_arms(&leg).pop().and_then(|(branch, _)| body.branches.get(&branch).copied()) {
                Some((Some(fork), _)) if fork == row => row_y + LINE_SPACE / 3,
                Some((_, Some(join))) if join == row => row_y - LINE_SPACE / 3,
                _ => row_y,
            };
            bottom = bottom.max(y + 5);
            let title = merged_dot_title(&lines.into_iter().map(|l| (None, l)).collect::<Vec<_>>());
            let rv = Rv::new(rv_attrs::DOT).events(&events).var(rap.name()).row(r).drop(drop).attrs();
            let svg = if drop {
                let data = DropDotData { hash, dot_x: x, dot_y: y, title, p1x: x - 3, p1y: y - 1, p2x: x + 3, p2y: y - 1, p3x: x, p3y: y + 3 };
                registry.render("drop_dot_template", &WithRv { data: &data, rv }).unwrap()
            } else {
                let data = EventDotData { hash, dot_x: x, dot_y: y, title };
                registry.render("dot_template", &WithRv { data: &data, rv }).unwrap()
            };
            col_dots.entry((fn_line, rap.name().clone(), row_y)).or_default().push(x);
            if y != row_y { dot_ys.insert((fn_line, rap.name().clone(), row_y, x), y); }
            dot_points.push((x, y));
            let entry = ensure_owner_entry(output, owner_key);
            let panel = if is_member { &mut entry.1 } else { &mut entry.0 };
            panel.dots.push_str(&svg);
        }
    }
    // Arrows: the model's, drawn by the default's arrow pass (lanes, logo lanes, clearance and route
    // repair: `render_arrows_string_external_events_version`), run on the
    // model's arrows as the walk's event kinds, against these dots and
    // strokes.
    let (events, ends, titles, end_ys) = model_arrow_events(bodies, vd, &columns, &|row| y_of(row), &col_dots, &dot_ys);
    let positions: BTreeSet<(i64, i64)> = dot_points.iter().copied().collect();
    let (legs, cols): (Vec<_>, Vec<_>) = strokes.iter().copied().partition(|((x1, _), (x2, _))| (x1 - x2).abs() > 0.5);
    let painted = render_given_arrows(output, vd, layout, registry, events, ends, titles, end_ys, col_lanes, positions, legs, cols);
    bottom.max(painted.ceil() as i64)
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
