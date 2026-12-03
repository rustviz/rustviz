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
use crate::facts::draw_model::{Arrow, BodyModel, CellRef, EffectKind as Fx, Interval, Lender, ModelBoundary, Permission, Selection};
use crate::facts::table::{FunctionStart, ObservedCell, RowPlanColumn, StateTable};
use super::titles::{self, ColumnIndex, SideFacts};
use crate::facts::semantics::{BorrowTarget, LoanKind, TransferKind};

/// The teaching-contract coverage check's model side (`RV3_CONTRACT=1`).
#[path = "contract.rs"]
pub(crate) mod contract;
#[path = "scope.rs"]
pub(crate) mod scope;

/// One function's model with what the renderer needs beside it: the
/// fork and join rows of each branch (by the leg label's branch key) and
/// the walk's annotations for the body.
pub(crate) struct SingleBody {
    pub drops: scope::DropFacts,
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
    /// Storage/drop boundaries keyed by MIR local and projection.
    pub scope_ends: crate::facts::ScopeEnds,
    pub exit_positions: BTreeMap<rustc_span::Span, (usize, usize)>,
    pub exit_scope_locals: BTreeMap<rustc_span::Span, BTreeSet<rustc_middle::mir::Local>>,
    /// Every loan's typed kind, including incoming and untracked loans.
    /// A release's kind is its loan's, never the binding's mutability.
    pub loan_kinds: BTreeMap<usize, LoanKind>,
    pub writes: Vec<(crate::facts::value_flow::ReferenceWrite, String)>,
    pub whole_copies: BTreeSet<(rustc_middle::mir::Location, rustc_middle::mir::Local, String)>,
    pub aggregate_copies: BTreeSet<(rustc_middle::mir::Location, rustc_middle::mir::Local, String)>,
    /// Box writes retain the existing Box replacement wording.
    pub deref_writes: BTreeSet<(String, usize)>,
    pub teaching: crate::facts::teaching::TeachingEffects,
}

pub(crate) fn reference_writes(
    tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts,
) -> Vec<(crate::facts::value_flow::ReferenceWrite, String)> {
    facts.value_flow.reference_writes.iter().map(|write| {
        let mut write = write.clone();
        // A standard mutable traversal's item is an element of its
        // collection, provided the reference slot hasn't been repointed.
        if write.referent.is_none() && write.whole_referent {
            let definitions = body.basic_blocks.iter().flat_map(|bb| &bb.statements).filter(|st|
                matches!(&st.kind, rustc_middle::mir::StatementKind::Assign(a) if a.0.as_local() == Some(write.local))).count();
            let address_taken = body.basic_blocks.iter().flat_map(|bb| &bb.statements).any(|st| matches!(&st.kind,
                rustc_middle::mir::StatementKind::Assign(a) if matches!(a.1,
                    rustc_middle::mir::Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Mut { .. }, p)
                    | rustc_middle::mir::Rvalue::RawPtr(_, p) if p.as_local() == Some(write.local))));
            if definitions == 1 && !address_taken {
                let mut heads = facts.iterators.iter().filter(|it| it.borrows_collection && it.collection && !it.moves_references
                        && it.opaque_item_loans.is_empty())
                    .filter(|it| it.bindings.iter().any(|b| b.local == write.local && b.part.as_deref() == Some("")
                        && body.local_decls[b.local].ty.ref_mutability().is_some_and(|m| m.is_mut())))
                    .filter_map(|it| it.head.as_ref().filter(|h| h.access == crate::facts::IteratorInput::Mutable));
                if let Some(head) = heads.next().filter(|_| heads.next().is_none()) {
                    write.referent = Some(format!("{}[_]", head.place.name));
                }
            }
        }
        let leg = crate::facts::draw_model::leg_label(&crate::facts::location_arms(tcx, body, facts, write.site.at));
        (write, leg)
    }).collect()
}

/// Box payload writes are distinct from writes through references.
pub(crate) fn deref_writes(
    tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts,
) -> BTreeSet<(String, usize)> {
    use rustc_middle::mir::{ProjectionElem, StatementKind, TerminatorKind};
    let mut out = BTreeSet::new();
    for data in body.basic_blocks.iter().filter(|b| !b.is_cleanup) {
        let destinations = data.statements.iter().filter_map(|stmt| match &stmt.kind {
            StatementKind::Assign(a) => Some((a.0, stmt.source_info.span)), _ => None,
        }).chain(match &data.terminator().kind {
            TerminatorKind::Call { destination, .. } => Some((*destination, data.terminator().source_info.span)), _ => None,
        });
        for (place, span) in destinations {
            if body.local_decls[place.local].ty.is_box() && place.projection.first() == Some(&ProjectionElem::Deref) {
                if let Some(name) = facts.bindings.locals.get(&place.local) {
                    out.insert((name.clone(), tcx.sess.source_map().lookup_char_pos(span.source_callsite().lo()).line));
                }
            }
        }
    }
    out
}

/// Source positions label exact MIR cleanup sites; they do not decide
/// which local an exit ends. Columns distinguish two `?`s on one row.
pub(crate) fn exit_positions(
    tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts,
) -> BTreeMap<rustc_span::Span, (usize, usize)> {
    facts.columns.iter().flat_map(|c| facts.scope_ends.for_place(c.local, &c.name))
        .filter_map(|end| end.site).map(|site| {
            let pos = tcx.sess.source_map().lookup_char_pos(site.source_callsite().lo());
            (site, (pos.line, pos.col.0 + 1))
        }).collect()
}

/// Each loan's kind by identity, including loans without a displayed Borrow fact.
pub(crate) fn loan_kinds(facts: &crate::facts::BodyFacts) -> BTreeMap<usize, LoanKind> {
    facts.loans.iter().map(|loan| (loan.loan, LoanKind::from_fact(loan.kind))).collect()
}

/// Only a unique compiler local identifies a displayed column unambiguously.
fn model_column_local(body: &SingleBody, name: &str) -> Option<rustc_middle::mir::Local> {
    let locals = &body.model.places.get(name)?.locals;
    if locals.len() == 1 { locals.iter().next().copied() } else { None }
}

/// A displayed arrow may coalesce MIR occurrences. Only facts agreed by all
/// its loans can describe the borrowed place; display equality is not loan identity.
fn arrow_borrow_facts(
    body: &SingleBody, table: &StateTable, arrow: &Arrow,
    local: Option<rustc_middle::mir::Local>, name: &str,
) -> (BorrowTarget, Option<crate::facts::semantics::ValueType>) {
    let mut facts = body.model.arrow_records.iter().filter(|r| r.arrow == *arrow)
        .filter_map(|r| r.loan).map(|id| table.loan(body.function, id)
            .map(|loan| (loan.target_for(local, name), loan.borrowed_type)));
    let Some(Some(first)) = facts.next() else { return (BorrowTarget::Unknown, None) };
    if facts.all(|other| other == Some(first)) { first } else { (BorrowTarget::Unknown, None) }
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

/// A break/continue ends only locals whose rustc variable scope is
/// inside its resolved target. Shared MIR cleanup can also include an
/// outer local dropped later after the target, so cleanup alone does not
/// prove that the jump leaves that local's scope.
pub(crate) fn exit_scope_locals(
    tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts,
    def_id: rustc_span::def_id::LocalDefId,
) -> BTreeMap<rustc_span::Span, BTreeSet<rustc_middle::mir::Local>> {
    struct V<'a, 'tcx> {
        tcx: rustc_middle::ty::TyCtxt<'tcx>,
        scopes: BTreeMap<rustc_middle::mir::Local, rustc_hir::HirId>,
        out: &'a mut BTreeMap<rustc_span::Span, BTreeSet<rustc_middle::mir::Local>>,
    }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'_, 'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            if let rustc_hir::ExprKind::Break(dest, _) | rustc_hir::ExprKind::Continue(dest) = e.kind {
                if let Ok(target) = dest.target_id {
                    let locals = self.scopes.iter().filter(|(_, scope)| **scope == target
                        || self.tcx.hir_parent_iter(**scope).any(|(id, _)| id == target))
                        .map(|(local, _)| *local).collect();
                    self.out.insert(e.span.source_callsite().with_parent(None), locals);
                }
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let tree = tcx.region_scope_tree(def_id);
    let mut scopes = BTreeMap::new();
    #[expect(clippy::iter_over_hash_type, reason = "the declaration map is inverted into a sorted map keyed by MIR local")]
    for (&id, &local) in &facts.bindings.declarations {
        if let Some(scope) = tree.var_scope(id.local_id).and_then(|scope| scope.hir_id(tree)) {
            scopes.insert(local, scope);
        }
    }
    let mut out = BTreeMap::new();
    let mut v = V { tcx, scopes, out: &mut out };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    out
}

/// The permission a cell shows (`draw_model`'s rule, which is private).
fn permission_of(cell: crate::facts::table::RowCell<'_>) -> Permission {
    crate::facts::draw_model::Drawn::of(cell).permission()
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

/// One sentence template for both a transfer dot and its return arrow.
fn transfer_title(body: &SingleBody, transfer: &crate::facts::draw_model::transfers::Transfer, leg: &str, exit: Option<&str>) -> String {
    let source = styled_name_html(&transfer.source);
    let destination = styled_name_html(&transfer.destination);
    let mut text = match transfer.how {
        "constant" if transfer.alternative => format!("{destination} can be initialized with the constant {source}"),
        "constant" => format!("{destination} is initialized with the constant {source}"),
        "copy" => format!("Copy from {source} to {destination}"),
        _ => format!("Move from {source} to {destination}"),
    };
    if transfer.alternative && transfer.how != "constant" { text.push_str(" is possible here"); }
    if transfer.reference { text.push_str(". The reference itself is transferred; the data it points to is not copied"); }
    if let Some(cond) = exit { text = format!("{cond}: {text}"); }
    else if !leg.is_empty() {
        let labels: Vec<_> = leg_arms(leg).into_iter().filter_map(|(branch, arm)|
            body.arm_labels.get(&branch)?.get(arm).cloned()).collect();
        if !labels.is_empty() { text = format!("On the {} path: {text}", styled_name_html(&labels.join(" / "))); }
    }
    text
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
        let column = |name: &str| (!name.ends_with("()")).then(|| shown(name)).flatten().and_then(|n| columns.get(&(body.fn_line, n)))
            .and_then(|(hash, _)| vd.timelines.get(hash)).map(|t| {
                let r = &t.resource_access_point;
                ResourceTy::Value(typed_rap(r, &vd.state_table, body.function, r.owner_local().or_else(|| r.ref_local())))
            });
        let is_caller = |name: &str| name == "the caller" || name == "caller" || name == "_0";
        let callee = |name: &str| name.trim_end_matches("()").to_owned();
        let mut function = |name: &str, record_call: Option<&str>, is_result: bool| {
            let name = callee(name);
            let last = |s: &str| s.rsplit("::").next().unwrap_or(s).to_owned();
            if !record_call.is_some_and(|c| last(c) == last(&name)) { return None; }
            let identity = record_call.and_then(|name| body.model.call_kinds.get(name)).copied()
                .unwrap_or(crate::facts::semantics::CallKind::Unknown);
            let named_call = identity == crate::facts::semantics::CallKind::Function;
            let mut rap = fns.get(&name).cloned().unwrap_or_else(|| {
                let next = next_hash + made.len() as u64;
                let hash = *made.entry(name.clone()).or_insert(next);
                ResourceAccessPoint::Function(crate::svg_generator::data::Function {
                    call_kind: Some(identity), mir_result: is_result && named_call, mir_constructor: identity == crate::facts::semantics::CallKind::Constructor, operator: false, call_receiver: None, receiver_has_empty_args: false,
                    inline_closure: false, callable_result: false, result_path: Vec::new(), result_is_resource: false, result_try: None,
                    name, hash, drops_arg: Default::default(), rc_call: None, cast_to: None, inside: None,
                })
            });
            if let ResourceAccessPoint::Function(ref mut f) = rap {
                f.call_kind = Some(if f.mir_constructor { crate::facts::semantics::CallKind::Constructor } else { identity });
                if is_result && named_call && !f.mir_constructor { f.mir_result = true; }
            }
            Some(ResourceTy::Value(rap))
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
            if contract::enabled() { contract::param_arrow(body, &param.name(), rv_attrs::line_of(r, &vd.panel_lines).unwrap_or(b.row)); }
            out.push((r, ExternalEvent::InitRefParam { param, id, own_param: None, in_pattern: None, rest: None }));
        }
        if std::env::var_os("RV3_ARROWS_DUMP").is_some() {
            for arrow in &body.model.arrows { eprintln!("RV3_ARROWS_DUMP fn {} {:?}", body.fn_line, arrow); }
            for rec in &body.model.arrow_records { eprintln!("RV3_RECORD_DUMP fn {} body {} {:?} at {:?} place {:?} label {:?} projected {} transfer {} edge {:?} call {:?} from_call {:?} via {:?} staged_branch_result {}",
                body.fn_line, rec.body, rec.arrow, rec.at, rec.place, rec.place_label, rec.projected, rec.transfer, rec.edge, rec.call, rec.from_call, rec.via, rec.staged_branch_result); }
        }
        // A projected result can be extracted on a later arm row. Keep
        // the producer's MIR call row independently of that transfer row.
        let row_calls: BTreeSet<(usize, String)> = body.model.arrow_records.iter().flat_map(|r| {
            let at_transfer = r.call.as_deref().map(|c| (arrow_row(&r.arrow), c.rsplit("::").next().unwrap_or(c).to_owned()));
            let at_producer = r.call_result.as_ref().zip(r.from_call.as_deref())
                .map(|(o, c)| (o.row, c.rsplit("::").next().unwrap_or(c).to_owned()));
            at_transfer.into_iter().chain(at_producer)
        }).collect();
        // (RV3_CONTRACT: the model arrows drawn, and why each other one isn't.)
        let mut drawn: BTreeSet<Arrow> = BTreeSet::new();
        let mut skipped: BTreeMap<Arrow, &'static str> = BTreeMap::new();
        let mut skip = |arrow: &Arrow, why: &'static str| { skipped.entry(arrow.clone()).or_insert(why); };
        let mut return_titles: BTreeMap<(usize, u64, bool), usize> = BTreeMap::new();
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
            let rec = recs.iter().find(|r| r.call_result.as_ref().is_some_and(|o| !o.projection.is_empty() || o.borrow.is_some()))
                .or_else(|| recs.iter().find(|r| r.from_call.is_some() || r.via.is_some() || r.call.is_some() || r.projected))
                .or(recs.first()).copied();
            let via = recs.iter().find_map(|r| r.via.clone());
            // The place the record names, when the column it's drawn on is
            // another (a pointee `*b` drawn on `b`'s column, a field `p.a`
            // moved out of `p`), as the source writes it (`self.n`, not
            // `(*self).n`), compared with the drawn column below. A label
            // with no source form (`arr[_]`, `(opt as Some).0`) isn't named:
            // the title says it's part of the column.
            let named = rec.filter(|r| r.projected && matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. } | Arrow::Borrow { .. } | Arrow::Return { .. }))
                .and_then(|r| payload_source(body, arrow).or_else(|| r.place_label.as_deref().and_then(source_place_label)));
            let to_place = match arrow {
                Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. } if to.starts_with('*') => Some(to.clone()),
                _ => None,
            };

            let unique = rec.is_some_and(|r| r.transfer_kind() == TransferKind::Borrow(LoanKind::Unique))
                || matches!(arrow, Arrow::Borrow { kind, .. } if LoanKind::from_fact(kind) == LoanKind::Unique);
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
            // (A closure call's result is stated on the written call's mark,
            // the called closure's dot, or on its destination's bind.)
            if [&from, &to].iter().any(|n| column(n).is_none() && protocol(body, row, n).is_some()) {
                skip(arrow, if recs.iter().any(|r| r.callable.is_some()) { "closure_call_result" } else { "protocol" });
                continue;
            }
            if is_caller(&to) && column(&from).is_none() && body.model.return_is_unit { skip(arrow, "unit_return"); continue; }
            let Some((r, y)) = y_of(row) else { skip(arrow, "no_row"); continue };
            // (A projected place with a column of its own, `p.a`, is drawn
            // from that column; one with no column of its own, `(opt as
            // Some).0` or `o.0`, from the drawn column of its MIR place.)
            // (A pointee, `*b`, is never its reference's own column.)
            let own_column = |l: &str| !l.starts_with('*') && !l.starts_with('(') && column(l).is_some()
                && (rec.is_none_or(|r| r.via.is_none())
                    || shown(l).is_some_and(|n| col_dots.contains_key(&(body.fn_line, n, y))));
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
            if callee(&from).ends_with('!') || callee(&to).ends_with('!') { skip(arrow, "macro"); continue; }
            let dots_of = |name: &str| shown(name).and_then(|n| col_dots.get(&(body.fn_line, n, y)));
            let (from_dots, to_dots) = (dots_of(&from), dots_of(&to));
            if column(&from).is_some() && from_dots.is_none() || column(&to).is_some() && to_dots.is_none() { skip(arrow, if column(&from).is_some() && from_dots.is_none() { "no_source_dot" } else { "no_destination_dot" }); continue; }
            let from_ty = column(&from).or_else(|| function(&from, result_call.as_deref(), true));
            let to_ty = if is_caller(&to) { Some(ResourceTy::Caller) } else { column(&to).or_else(|| function(&to, record_call.as_deref(), false)) };
            let (from_name, to_name) = (from.clone(), to.clone());
            let no_source = from_ty.is_none();
            let (Some(mut from_base), Some(to_base)) = (from_ty, to_ty) else { skip(arrow, if no_source { "no_source_endpoint" } else { "no_destination_endpoint" }); continue };
            // (`Rc::clone`'s result is another owner of the same value, #373:
            // from the producer call's resolved callee.)
            if let Some(rc) = recs.iter().find_map(|r| r.call_result.as_ref()).and_then(|o| body.model.rc_calls.get(&o.at)) {
                if let ResourceTy::Value(rap @ ResourceAccessPoint::Function(_)) = &from_base {
                    from_base = ResourceTy::Value(rap.with_rc_call(*rc));
                }
            }
            let from_fn = matches!(from_base, ResourceTy::Value(ResourceAccessPoint::Function(_)));
            let to_fn = matches!(to_base, ResourceTy::Value(ResourceAccessPoint::Function(_)));
            // A shared function icon identifies a callee, not an invocation:
            // `f(f(x))` still transfers between two distinct MIR calls.
            let distinct_calls = from_fn && to_fn && recs.iter().any(|r| r.consumer.is_some() && r.consumer != r.at);
            if !matches!(arrow, Arrow::Release { .. }) && !distinct_calls
                && from_base.extract_rap().zip(to_base.extract_rap()).is_some_and(|(a, b)| a.hash() == b.hash()) { skip(arrow, "same_endpoint"); continue; }
            // Distinct producer calls into the same outer call on one row
            // (`one_and_two(true, String::new(), String::new(), String::new())`)
            // each emit their own arrow.
            let count = if from_fn && to_fn {
                let distinct: BTreeSet<&str> = recs.iter()
                    .filter(|r| r.from_call.is_some() && r.call.is_some())
                    .filter_map(|r| r.at.as_deref()).collect();
                distinct.len().max(1)
            } else { 1 };
            let return_reborrow = matches!(arrow, Arrow::Return { .. })
                && rec.is_some_and(|r| matches!(r.transfer_kind(), TransferKind::Borrow(_)));
            let copied = matches!(arrow, Arrow::Move { .. } | Arrow::Return { .. })
                && (return_reborrow || rec.is_some_and(|r| r.transfer_kind() == TransferKind::Copy));
            let staged = recs.iter().any(|r| r.staged_branch_result);
            // (One part, when every occurrence behind the arrow names the same.)
            let parts: BTreeSet<&String> = recs.iter().filter_map(|r| r.destination_part.as_ref()).collect();
            let destination_part = (parts.len() == 1 && recs.iter().all(|r| r.destination_part.is_some()))
                .then(|| parts.first().map(|p| (*p).clone())).flatten();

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
                        if let Some(&dy) = dot_ys.get(&(body.fn_line, n, y, x)) { end_ys.insert((id, *rap.hash()), dy); }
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
                    Arrow::Borrow { kind, .. } if to_fn && LoanKind::from_fact(kind).exclusive() => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: true });
                        let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                            model_column_local(body, &from.name()), &from.name()).0;
                        // The call template's freeze clause concerns the whole referent.
                        // A projected borrow restricts only that projected place.
                        let is_reborrow = from.is_ref() && target == BorrowTarget::Referent;
                        let of_ref_var = from.is_ref() && target == BorrowTarget::BindingSlot;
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
                        let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                            model_column_local(body, &from.name()), &from.name()).0;
                        let of_ref_var = from.is_ref() && target == BorrowTarget::BindingSlot;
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
                    Arrow::Borrow { kind, .. } if LoanKind::from_fact(kind).exclusive() => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: true });
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Borrow { mutable: true });
                        let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                            model_column_local(body, &from.name()), &from.name()).0;
                        let is_reborrow = from.is_ref() && matches!(target, BorrowTarget::Referent | BorrowTarget::Projected);
                        let of_ref_var = from.is_ref() && target == BorrowTarget::BindingSlot;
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
                    Arrow::Borrow { .. } => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: false });
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Borrow { mutable: false });
                        let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                            model_column_local(body, &from.name()), &from.name()).0;
                        let is_reborrow = from.is_ref() && matches!(target, BorrowTarget::Referent | BorrowTarget::Projected);
                        let of_ref_var = from.is_ref() && target == BorrowTarget::BindingSlot;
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
                    Arrow::Release { loan, .. } => {
                        loans.insert(id, vec![*loan]);
                        let loan_info = vd.state_table.loan(body.function, *loan);
                        // A loan of the reference column itself (its slot), not of
                        // what it points to: the model's `Lender::Column`.
                        let of_ref_var = to.is_ref() && loan_info.is_some_and(|info|
                            info.target_for(model_column_local(body, &to.name()), &to.name()) == BorrowTarget::BindingSlot);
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
                        if body.loan_kinds.get(loan).is_some_and(|kind| kind.exclusive()) {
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
                } else if let Some(origin) = rec.and_then(|r| r.call_result.as_ref())
                    .filter(|o| !o.projection.is_empty() || o.borrow.is_some()) {
                    let (_, to_ty) = ResourceAccessPoint_extract(&ev);
                    let to_name = if matches!(to_ty, ResourceTy::Caller) { "the caller".to_owned() } else { to_ty.name() };
                    // One drawn arrow may stand for several MIR transfers.
                    // Do not choose one projection as their definite source.
                    let alternatives: BTreeSet<_> = recs.iter().filter_map(|r| r.call_result.as_ref().map(|o|
                        crate::svg_generator::hover_messages::projected_call_result(
                            o, r.from_call.as_deref().unwrap_or(&from_name), &to_name,
                            r.copy_value.unwrap_or(copied || matches!(arrow, Arrow::Copy { .. })),
                        ))).collect();
                    let title = if alternatives.len() > 1 {
                        format!("Depending on the transfer, one of the following applies: {}", alternatives.into_iter().collect::<Vec<_>>().join("; or: "))
                    } else {
                        crate::svg_generator::hover_messages::projected_call_result(
                            origin, result_call.as_deref().unwrap_or(&from_name), &to_name, copied || matches!(arrow, Arrow::Copy { .. }),
                        )
                    };
                    titles.insert(id, title);
                } else if matches!(arrow, Arrow::Return { .. }) && from_fn && rec.is_some_and(|r| !r.provenance_known) {
                    let kind = match rec.and_then(|r| r.value_type).and_then(|t| t.reference) {
                        Some(LoanKind::Mutable) => "mutable reference",
                        Some(LoanKind::Shared) => "shared reference",
                        _ => "reference",
                    };
                    titles.insert(id, format!("The caller receives the {kind} {}() returns; the data it points to is not copied. The reference remains subject to the call's lifetime constraints; its referent is not established here", styled_name_html(&from_name)));
                } else if return_reborrow || matches!(arrow, Arrow::Return { .. }) && body.model.return_is_ref {
                    let (from_ty, _) = ResourceAccessPoint_extract(&ev);
                    let kind = if rec.is_some_and(|r| r.transfer_kind() == TransferKind::Borrow(LoanKind::Mutable)) { "a mutable reference" } else { "a reference" };
                    let target = styled_name_html(&named.clone().unwrap_or_else(|| from_ty.name()));
                    let through = styled_name_html(&from_ty.name());
                    let title = if !return_reborrow {
                        format!("The reference from {through} is returned to the caller; the data it points to is not copied")
                    } else { match &via {
                        Some(v) => format!("{kind} into {target} (from {}), reborrowed through {through}, is returned to the caller; the data it points to is not copied", styled_name_html(v)),
                        None => format!("{kind} to {target}, reborrowed through {through}, is returned to the caller; the data it points to is not copied"),
                    }
                    };
                    let title = if body.model.return_is_ref {
                        format!("{title}. The caller receives a reference, so the borrow continues.")
                    } else { title };
                    titles.insert(id, title);
                } else if let (Arrow::Borrow { .. }, Some(v)) = (arrow, &via) {
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    let what = match &ev {
                        ExternalEvent::MutableBorrow { .. } | ExternalEvent::PassByMutableReference { .. } => "Mutable borrow",
                        _ => "Immutable borrow",
                    };
                    let source = styled_name_html(&named.clone().unwrap_or_else(|| from_ty.name()));
                    let to_name = to_place.clone().unwrap_or_else(|| to_ty.name());
                    let title = if rec.is_some_and(|r| !r.provenance_known) {
                        let kind = if matches!(arrow, Arrow::Borrow { kind: "mut", .. }) { "mutable" } else { "shared" };
                        format!("The {kind} borrow of {} stays live while {} is in use because of {}'s lifetime constraint; the result's referent, if any, is not established here",
                            source, styled_name_html(&to_name), styled_name_html(v))
                    } else {
                        format!("{what} from {source} to {} (via {})", styled_name_html(&to_name), styled_name_html(v))
                    };
                    titles.insert(id, title);
                } else if let (true, Some(part)) = (from_fn, destination_part.as_ref()) {
                    // T2: the part of its destination a call result goes to
                    // (`IpAddr::V6(String::from(..))`, `Cons(1, Box::new(..))`).
                    let how = if matches!(&ev, ExternalEvent::Copy { .. }) { "copied" } else { "moved" };
                    titles.insert(id, format!("The value {}() returns is {how} into {}", styled_name_html(&from_name), styled_name_html(part)));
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
                if matches!(arrow, Arrow::Return { .. }) {
                    let (from, _) = ResourceAccessPoint_extract(&ev);
                    let mut clauses = Vec::new();
                    for transfer in body.model.transfers.iter().filter(|t| t.returned && t.column == from.name()) {
                        if !recs.iter().any(|r| r.at.as_deref() == Some(format!("{:?}", transfer.at).as_str())) { continue; }
                        let Some(boundary) = body.model.places.get(&transfer.column).and_then(|p|
                            p.boundaries.iter().find(|b| b.at == Some(transfer.at))) else { continue; };
                        let text = transfer_title(body, transfer, &boundary.leg, None);
                        if !clauses.contains(&text) { clauses.push(text); }
                    }
                    if !clauses.is_empty() {
                        // (A returned reference keeps the caller's loan: keep
                        // ast-retref's continuation clause with the exact source.)
                        let more = if body.model.return_is_ref { ". The caller receives a reference, so the borrow continues." } else { "" };
                        titles.insert(id, format!("{}{more}", clauses.join("; ")));
                    }
                }
                if contract::enabled() {
                    let (f, t) = ResourceAccessPoint_extract(&ev);
                    let line = rv_attrs::line_of(r, &vd.panel_lines).unwrap_or(row);
                    contract::arrow(body, arrow, rec, &f.name(), &t.name(), line, copied, &vd.state_table);
                    drawn.insert(arrow.clone());
                }
                // Several projected returns can share a drawn source column
                // and row. Give that endpoint one arrow with every clause;
                // stacking identical shafts would hide both arrowheads.
                if matches!(arrow, Arrow::Return { .. }) {
                    let (from, _) = ResourceAccessPoint_extract(&ev);
                    if let Some((rap, title)) = from.extract_rap().zip(titles.get(&id).cloned()) {
                        let key = (r, *rap.hash(), copied);
                        if let Some(previous) = return_titles.get(&key) {
                            let text = titles.get_mut(previous).expect("recorded return title");
                            if *text != title { text.push_str("; "); text.push_str(&title); }
                            continue;
                        }
                        return_titles.insert(key, id);
                    }
                }
                out.push((r, ev));
            }
        }
        if contract::enabled() {
            // (Source rows as the code panel numbers them, as marks are.)
            let panel = |line: usize| vd.row_lines.iter().position(|l| *l == Some(line)).and_then(|r| vd.panel_lines.get(r).copied().flatten());
            contract::transfers(body, &drawn, &skipped, &vd.source_lines, &panel);
            contract::body_census(body, &vd.state_table, &panel);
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

/// One drawn arrow can coalesce alternatives (`A(x) | B(x)`) or several
/// transfers. Name the payload only when all occurrences agree; otherwise
/// keep the true generic partial-transfer clause.
fn payload_source(body: &SingleBody, arrow: &Arrow) -> Option<String> {
    let labels: BTreeSet<String> = body.model.arrow_records.iter().filter(|r| &r.arrow == arrow)
        .map(|r| r.payload_label.clone()).collect::<Option<_>>()?;
    let labels: Vec<_> = labels.into_iter().collect();
    match labels.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        _ => None,
    }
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
    for r in &body.model.arrow_records {
        if arrow_row(&r.arrow) == line && r.call.as_deref().is_some_and(|c| c.rsplit("::").next() == Some(last)) {
            tag = tag.or(match r.protocol {
                Some("for-loop") => Some(Protocol::ForLoop),
                Some("try") => Some(Protocol::Try),
                Some("closure-call") => Some(Protocol::Call),
                Some("deref") => Some(Protocol::Deref),
                Some("index") => Some(Protocol::Index),
                _ => None,
            });
        }
        if (arrow_row(&r.arrow) == line || r.call_result.as_ref().is_some_and(|o| o.row == line))
            && r.from_call.as_deref().is_some_and(|c| c.rsplit("::").next() == Some(last)) {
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

/// Adapt the old sentence-template arguments from the MIR type. This
/// copy is local to the single renderer; it never changes registrations,
/// the default renderer, or the fact that generic drop glue may run.
fn typed_rap(rap: &ResourceAccessPoint, table: &StateTable, function: FunctionStart, local: Option<rustc_middle::mir::Local>) -> ResourceAccessPoint {
    let ty = table.column_value_type(function, rap.name(), local);
    let copy = ty.is_some_and(|t| t.copy);
    let value = !ty.is_some_and(|t| t.resource);
    let mut out = rap.clone();
    match &mut out {
        ResourceAccessPoint::Owner(o) => { o.is_copy = copy; o.is_plain_value = value && !copy; }
        ResourceAccessPoint::Struct(o) => { o.is_copy = copy; o.is_plain_value = value && !copy; }
        ResourceAccessPoint::StaticRef(r) => { r.pointee_copy = !ty.and_then(|t| t.referent_resource).unwrap_or(false); }
        ResourceAccessPoint::MutRef(r) => { r.pointee_copy = !ty.and_then(|t| t.referent_resource).unwrap_or(false); }
        _ => {}
    }
    out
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
    fn mir_type_words(&self) -> bool { true }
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
    drawn_leg: &dyn Fn(&str) -> String,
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
        if *r > row || drawn_leg(l) != leg { continue; }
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
            if *r <= row || drawn_leg(l) != leg { continue; }
            let Some(obs) = table.row_plan_cell(body.function, col, pt) else { continue };
            if !matches_state(obs) { continue; }
            if first.as_ref().is_none_or(|(b, _)| *r < *b) { first = Some((*r, obs)); }
        }
        if let Some((_, obs)) = first { return Some(obs); }
        for ((l, r), &cref) in &place.cell_after {
            if *r <= row || drawn_leg(l) != leg { continue; }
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
            if *r > row || drawn_leg(l) != prefix { continue; }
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
        return format!("An exclusive borrow prevents using {n} here");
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

/// Lender claims require an exact model observation. Permission equality
/// cannot identify a loan: two arms may have the same rights but different
/// referents. Only explicit same-leg carried rows inherit an observation.
fn reference_lenders_at(
    body: &SingleBody,
    table: &StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &str,
    row: usize,
    columns: &BodyColumns<'_>,
) -> Option<BTreeSet<String>> {
    if !rap.is_ref() { return None; }
    // A trunk row uses the table's merged post-row state, not an individual
    // arm with the same permissions. The equal floor forbids borrowing a
    // neighbouring row's state. Arm strokes use their exact model cell below.
    if leg.is_empty() {
        if let Some(cell) = table.cell(body.function, rap.name(), row, row) {
            return titles::reference_lenders(rap, table, body.function, &cell, columns);
        }
    }
    let key = (leg.to_owned(), row);
    let cref = place.cell_after.get(&key).or_else(|| {
        let from = place.carried.get(leg)?.iter().find(|carried| carried.row == row)?.from;
        place.cell_after.get(&(leg.to_owned(), from))
    });
    let Some(cref) = cref else {
        // A signature is a model boundary even when no MIR sample runs on
        // that row. Only the incoming parameter itself has this caller loan.
        let mut boundaries = place.boundaries.iter().filter(|b| b.row == row && b.leg == leg).peekable();
        if boundaries.peek().is_none() || !boundaries.all(|b| b.structure == "fn_entry") { return None; }
        let loan = table.incoming_reference_loan(body.function, rap.ref_local()?)?;
        return Some(BTreeSet::from([format!("the caller's value (initially {})", styled_name_html(&loan.lender))]));
    };
    let col = RowPlanColumn {
        name: rap.name(),
        local: place.locals.iter().copied().next().filter(|_| place.locals.len() == 1),
        locals: (!place.locals.is_empty()).then_some(&place.locals),
        synthetic: None,
    };
    let cell = resolve_cell(table, body.function, col, *cref)?.cell.ok()?;
    // A row can collapse several MIR alternatives into one drawn leg.
    // If its holder origins include another loan, this individual snapshot
    // does not establish the whole set. Do not turn it into a definite claim.
    if place.holder_sources.get(&row).and_then(|sources| sources.get(rap.name()))
        .is_some_and(|sources| sources.iter().any(|id| !cell.holds.contains(id)))
    {
        return None;
    }
    titles::reference_lenders(rap, table, body.function, cell, columns)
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
    drawn_leg: &dyn Fn(&str) -> String,
    entering: bool,
    gives_value: bool,
) -> String {
    let table = &vd.state_table;
    let obs = stroke_cell(body, table, place, rap, leg, row, state, drawn_leg, entering, gives_value);
    let unique_capture = rap.is_ref() && state.mutable
        && obs.and_then(|o| o.cell.ok()).is_some_and(|cell| cell.lent.iter().any(|loan| LoanKind::from_fact(loan.kind) == LoanKind::Unique));
    let mut title = if unique_capture {
        let n = styled_name_html(rap.name());
        format!("{n} is uniquely borrowed by the closure. The closure can write through its captured reference to {n}; other code cannot use {n} while this borrow is live")
    } else if let Some(obs) = obs {
        let unreached = vd
            .approx_notes
            .iter()
            .any(|note| matches!(note, ApproxNote::UnreachedValue { hash } if hash == rap.hash()));
        let captures = table.closure_captures(body.function, rap.name()).unwrap_or(0);
        let cell_opt = obs.cell.ok();
        let fallback = |st: &State, _with_row: bool| {
            titles::model_owner_fallback_title(rap, st, captures, cell_opt)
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
    for branch in place.join_cells.iter().filter(|((l, r), _)| *r == row && drawn_leg(l) == leg).flat_map(|(_, branches)| branches) {
        if let Some(jc) = table.join_cell(body.function.body, *branch, rap) {
            if jc.runtime_init == Some(crate::facts::table::Init::Own) && !titles::has_partial_move(&jc.cell) {
                title.push_str(&join_reason(rap.name(), jc));
            }
        }
    }
    let title = match reference_lenders_at(body, table, place, rap, leg, row, columns) {
        Some(lenders) => format!("{title}. {}", titles::reference_lender_title(rap, &lenders)),
        None => title,
    };
    if table.segment_never_runs(body.function, row) {
        titles::unreachable_title(true, &title)
    } else {
        title
    }
}

/// A move on an exiting path contributes no state to the continuation.
fn join_reason(name: &str, jc: &crate::facts::table::JoinCell) -> String {
    let n = styled_name_html(name);
    let mut reason = if jc.change.replaces_moved {
        format!(". On paths that moved out of {n} and reach here, an assignment provides a replacement")
    } else if jc.change.writes_on_all_paths {
        format!(". An assignment initializes {n} on every path that reaches this point")
    } else if jc.change.wrote {
        format!(". On a path with an assignment, {n} holds the assigned value; the other incoming paths leave it initialized")
    } else { String::new() };
    if !jc.leaving_moves.is_empty() {
        // Several move sites can belong to one arm, so their count does
        // not prove how many source branches moved the value.
        reason.push_str(&format!(". A branch that moved {n} {} before this join",
            if jc.leaving_moves.iter().all(|returns| *returns) { "returned" } else { "left" }));
    } else if jc.has_leaving_paths {
        reason.push_str(". A branch exits without reaching this join; it contributes no value here");
    }
    reason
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
    fn_line: usize,
    local: Option<rustc_middle::mir::Local>,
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
    /// Scope ends this dot already states (`exit_scope_title`), so the
    /// drop census doesn't state them again.
    stated_ends: Vec<crate::facts::ScopeEnd>,
}

// The SVG pass coalesces coincident copies of a mark. A neighbour's
// explanatory clause must reach each copy or their titles would diverge.
fn append_drop_note(dots: &mut [SingleDot], index: usize, text: &str) {
    let d = &dots[index];
    let key = (d.fn_line, d.local, d.hash, d.row, d.x, d.y);
    for d in dots.iter_mut().filter(|d| (d.fn_line, d.local, d.hash, d.row, d.x, d.y) == key) {
        if !d.lines.iter().any(|line| line == text) { d.lines.push(text.to_owned()); }
    }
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
    source_to_panel: &'a BTreeMap<usize, usize>,
    body: &'a SingleBody,
    table: &'a StateTable,
    rap: &'a ResourceAccessPoint,
    place: &'a crate::facts::draw_model::PlaceModel,
    /// (row, scope end) for every exit scope end a dot states.
    stated_ends: std::cell::RefCell<Vec<(usize, crate::facts::ScopeEnd)>>,
    cols: &'a BodyColumns<'a>,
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
    fn part_moved_out(&self, b: &ModelBoundary) -> Option<(Option<String>, Option<String>)> {
        if !b.effects.is_empty() || b.attachment != Some(crate::facts::draw_model::Attachment::Place) || !b.changed { return None; }
        let ivs = self.place.legs.get(&b.leg)?;
        let before = ivs.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| iv.from)?;
        let after = ivs.iter().filter(|iv| iv.from == b.row).last()?;
        if before.state.init != "own" || before.state.partial || !after.state.partial || !has_value(&after.state) { return None; }
        let at = b.at.map(|at| format!("{at:?}"));
        Some(self.body.model.arrow_records.iter().find_map(|r| match &r.arrow {
            Arrow::Move { to, .. } if r.projected && r.at == at && at.is_some() => {
                // Keep the existing destination clause for parent columns.
                // Only attach the new exact label when this record identifies
                // the displayed source column itself.
                let part = r.from_columns.iter().any(|c| c == self.rap.name()).then(||
                    payload_source(self.body, &r.arrow).or_else(|| r.place_label.as_deref().and_then(source_place_label))).flatten();
                Some((part, shown(to)))
            }
            _ => None,
        }).unwrap_or_default())
    }

    /// Projected moves out of `name` on `row` (e.g. `*b`, `arr[0]`, `(opt as Some).0`),
    /// from `Cell::why` (`Why::FieldMoved`) and `ArrowRecord.projected`.
    fn projected_moves_at(&self, b: &ModelBoundary, after_cell: Option<&crate::facts::table::Cell>) -> Vec<(String, Option<String>)> {
        use crate::facts::table::Why;
        let row = b.row;
        let at = b.at.map(|at| format!("{at:?}"));
        let name = self.rap.name();
        let mut out: Vec<(String, Option<String>)> = Vec::new();
        if let Some(cell) = after_cell {
            for w in &cell.why {
                if let Why::FieldMoved { field, to } = w {
                    let dest = (!to.is_empty()).then(|| to.clone());
                    let label = self.body.model.arrow_records.iter().filter(|r| r.at == at && at.is_some())
                        .find(|r| r.place_label.as_ref() == Some(field)).and_then(|r| payload_source(self.body, &r.arrow)).unwrap_or_else(|| field.clone());
                    if !out.iter().any(|(f, _)| f == &label) {
                        out.push((label, dest));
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
            if rec.payload_label.is_some() && (rec.at != at || at.is_none()) { continue; }
            let Arrow::Move { from, to, .. } = &rec.arrow else { continue };
            let Some(label) = rec.place_label.as_deref() else { continue };
            let is_sub = label == deref_self
                || label.starts_with(&dot_prefix)
                || label.starts_with(&idx_prefix)
                || label.starts_with(&enum_prefix)
                || shown(from).as_deref() == Some(name.as_str()) && label != name.as_str();
            let payload = payload_source(self.body, &rec.arrow);
            let display = payload.as_deref().unwrap_or(label);
            if is_sub && !display.starts_with('(') && !out.iter().any(|(f, _)| f == display) {
                let dest = if to == "_0" || to == "the caller" { Some("<return>".to_owned()) } else { shown(to) };
                out.push((display.to_owned(), dest));
            }
        }
        out
    }

    /// Join text has one producer for structural and deferred bindings.
    fn join_title(&self, branch: Option<rustc_hir::HirId>, row: usize, before: Option<&Permission>) -> String {
        use crate::facts::table::Init;
        use crate::svg_generator::hover_messages as hm;
        let name = self.rap.name();
        let n = styled_name_html(name);
        let join_info = branch.and_then(|branch| self.table.join_cell(self.body.function.body, branch, self.rap));
        if let Some(jc) = join_info {
            let cell = &jc.cell;
            if cell.init == Init::Own && !titles::has_partial_move(cell) {
                let what = if self.rap.is_ref() {
                    if self.rap.is_mutref() { "a mutable reference" } else { "a shared reference" }
                } else if self.rap.holds_value() { "a value" } else { "a resource" };
                let mut text = if jc.runtime_init == Some(Init::Own) {
                    format!("On every path that reaches this point, {n} holds {what}")
                } else {
                    // A join with no executable predecessor is a
                    // borrow-checker observation, not runtime proof.
                    format!("On the paths checked by the borrow checker, {n} holds {what} at this join")
                };
                if jc.runtime_init == Some(Init::Own) {
                    text.push_str(&join_reason(name, jc));
                }
                if jc.shared_ref_unchanged.is_some() {
                    text.push_str(". It still holds the same shared reference; no branch assigned it a replacement");
                }
                if self.rap.is_ref() && cell.reference_live() == Some(false) {
                    text.push_str(". The reference is no longer used here; its slot is still initialized");
                }
                text
            } else if !self.rap.is_ref() && cell.init == Init::Maybe && cell.cause == Some("moved")
                && before.is_some_and(has_value)
                && !self.place.legs.values().flatten().any(|iv| iv.from == row && iv.to > row && iv.state.init == "own")
            {
                hm::event_dot_branch_merge_move(name, self.rap.holds_value(), self.rap.is_mut(), &self.rap.drop_note(), None, Some(cell))
            } else if cell.init == Init::Maybe {
                // `state_maybe_init` distinguishes moved, unassigned,
                // and imaginary paths from the cell's cause.
                hm::state_maybe_init(name, cell)
            } else if cell.init == Init::Unassigned {
                format!("The borrow checker considers {n} unassigned at this join; it cannot be used here")
            } else if cell.init == Init::Partly || titles::has_partial_move(cell) {
                titles::partly_moved_cell_title(
                    self.rap, self.table, self.body.function, row, cell,
                    &|f| self.table.join_field_cell(self.body.function, jc, f),
                )
                .unwrap_or_else(hm::event_dot_branch_merge_conditional_ends)
            } else if cell.init == Init::Moved {
                if jc.runtime_init == Some(Init::Moved) {
                    format!("{n}'s value was moved out on every path that reaches this point")
                } else {
                    format!("The borrow checker considers {n} moved at this join; it cannot be used here")
                }
            } else {
                hm::event_dot_branch_merge_conditional_ends()
            }
        } else {
            // Missing join inputs prove no claim about all branches.
            hm::event_dot_branch_merge_conditional_ends()
        }
    }

    /// The dot's event names (`data-rv-event`), sentences, and whether the drop triangle is drawn.
    #[allow(clippy::too_many_arguments)]
    fn dot(
        &self,
        b: &ModelBoundary,
        starts: bool,
        before: Option<&Permission>,
        continues: bool,
        continues_on_drawing: bool,
        reassigned: bool,
        leaves_undivided: bool,
    ) -> (Vec<&'static str>, Vec<String>, bool) {
        use crate::facts::table::{Init, Why};
        use crate::svg_generator::hover_messages as hm;

        let name = self.rap.name();
        let reference_store = self.body.writes.iter().any(|(w, _)|
            Some(w.site.at) == b.at && w.column == *name && self.place.locals.contains(&w.local));
        let reference_receipt = b.at.is_some_and(|at| self.body.writes.iter().any(|(w, _)|
            w.inputs.contains(&at) && w.column == *name && self.place.locals.contains(&w.local)));
        let whole_copy = b.at.is_some_and(|at| self.place.locals.iter().any(|local|
            self.body.whole_copies.contains(&(at, *local, name.clone()))));
        let component_copy = b.at.is_some_and(|at| self.place.locals.iter().any(|local|
            self.body.aggregate_copies.contains(&(at, *local, name.clone()))));
        let n = styled_name_html(name);
        let res = noun(self.rap);
        let mut events = Vec::new();
        let mut lines = Vec::new();
        let mut draw_drop = false;

        let before_obs = self.cell_before_at(&b.leg, b.row);
        let after_obs = self.cell_after_at(&b.leg, b.row);
        let before_cell = before_obs.and_then(|o| o.cell.ok());
        let after_cell = after_obs.and_then(|o| o.cell.ok());
        let drop_local = self.column_key().local;
        let scope_end = self.body.drops.end(drop_local, name, b.at);
        let drop_how = self.body.drops.how(drop_local, name, b).or_else(|| scope_end.as_ref().and_then(|end| {
            use crate::facts::schema::ScopeDrop;
            match end.effect {
                ScopeDrop::Empty => Some("nothing_to_drop"),
                ScopeDrop::Whole => Some("drops"),
                ScopeDrop::Conditional => Some("drops_if_init"),
                ScopeDrop::Remaining => Some("drops_rest"),
                _ => None,
            }
        }));
        let generic_drop = self.body.drops.generic(drop_local);
        let local = after_cell.or(before_cell).and_then(|c| c.local)
            .or_else(|| (self.place.locals.len() == 1).then(|| *self.place.locals.first().unwrap()));
        let destination_copy = self.table.column_value_type(self.body.function, name, local).is_some_and(|t| t.copy);

        match b.structure {
            "fork" => {
                events.push("branch");
                lines.push(format!("{n} has a separate timeline path for each branch of this conditional"));
            }
            "join" => {
                events.push("branch_join");
                // The model supplies the branch identity. Several nested
                // joins can share a printed row, so the row is not a key.
                let branch = b.branch.or_else(|| match self.place.cell_after.get(&(b.leg.clone(), b.row)) {
                    Some(CellRef::Join(branch)) => Some(*branch),
                    _ => None,
                });
                let text = self.join_title(branch, b.row, before);
                lines.push(text);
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
        let proj_moves = self.projected_moves_at(b, after_cell);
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
                    } else if destination_copy {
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
                                let how = match LoanKind::from_fact(kind) {
                                    LoanKind::Mutable => "mutably borrowed",
                                    LoanKind::Unique => "uniquely borrowed",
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
                Fx::Init if reference_store => { events.push("acquire"); }
                Fx::Init if self.rap.is_ref() => {
                    events.push("acquire");
                    if b.reassigned_value && before.is_some_and(has_value) {
                        lines.push(format!("{n} is assigned a new reference"));
                    }
                    if !b.effects.contains(&Fx::Borrow) && (!reassigned_val || !before.is_some_and(has_value)) {
                        let pointee_value = self.table.column_value_type(self.body.function, name, local).and_then(|t| t.referent_resource).map(|r| !r);
                        lines.push(match pointee_value {
                            Some(value) if self.rap.is_mutref() => hm::event_dot_mut_borrow(name, value),
                            Some(value) => hm::event_dot_static_borrow(name, value),
                            None => format!("{n} holds a reference"),
                        });
                    }
                }
                Fx::Init if after_cell.is_some_and(|c| c.holder_type != Some(crate::facts::schema::HolderType::Primitive)
                    && (self.rap.holds_borrow() || c.option_ref_copy().is_some())) => {
                    events.push("acquire");
                    if let Some(cell) = after_cell {
                        if b.reassigned_value {
                            lines.push(format!("{n} is assigned a new value"));
                        }
                        lines.push(titles::model_holder_title(self.rap, self.table, self.body.function, cell, self.cols));
                    }
                }
                Fx::Init if destination_copy || self.rap.is_plain_value() => {
                    events.push("acquire");
                    let from = self.arrows_at(b.row).find_map(|a| match a {
                        Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } if to == name => {
                            let f = shown(from)?;
                            self.body.model.places.contains_key(&f).then_some(f)
                        }
                        _ => None,
                    });
                    if reassigned_val && before.is_some_and(has_value) && (self.rap.is_copy_owner() || assigned_here || b.reassigned_value) {
                        lines.push(match from {
                            Some(f) if destination_copy && whole_copy => hm::event_dot_copyable_assign_copy(name, &f),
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
                // A receipt attached to a reference store changes its
                // referent. It does not move the reference itself.
                Fx::Move if reference_receipt => {}
                Fx::Move => {
                    events.push(if exit_cond.is_some() { "exit_path_move" } else { "move" });
                    // A copied sibling is not a whole-value move. Keep this
                    // distinction local to the transfer wording: a row's
                    // coalesced transfers do not decide drops on other exits.
                    let moves_whole = self.arrows_at(b.row).any(|a|
                        matches!(a, Arrow::Move { from, .. } | Arrow::Return { from, .. } if from == name)
                            && !is_projected_move_arrow(a));
                    if let Some((dest, passed)) = self.body.teaching.captures.get(&(name.clone(), b.row)) {
                        let dest = styled_name_html(dest);
                        let dest = if *passed { format!("the closure passed to {dest}") } else { format!("closure {dest}") };
                        lines.push(if self.rap.is_ref() {
                            let how = if self.rap.is_mutref() { "mutable" } else { "shared" };
                            format!("{n}'s {how} reference is moved into {dest}; the data it points to is not moved")
                        } else { format!("{n}'s {res} is moved into {dest}") });
                    } else if let Some(fates) = self.body.teaching.calls.get(&(name.clone(), b.row)) {
                        lines.push(hm::event_dot_closure_call_once(name, Some(fates), crate::svg_generator::data::CallTiming::Direct));
                    } else if !proj_moves.is_empty() && !moves_whole {
                        for (field, dest) in &proj_moves {
                            let f_html = styled_name_html(field);
                            // (The parent's noun names the whole; the moved
                            // part's own MIR type, when it has a column, says
                            // whether dropping it frees nothing.)
                            let part_value = self.table.column_value_type(self.body.function, field, self.column_key().local).is_some_and(|t| !t.resource);
                            let part = format!("Part of {n}'s {res} ({f_html})");
                            let line = match dest.as_deref() {
                                Some("drop") | Some("std::mem::drop") => hm::event_dot_move_to_drop(field, &"drop".to_owned(), part_value, ""),
                                Some("<return>") => format!("{part} is moved to the caller"),
                                Some(to) => format!("{part} is moved to {}", styled_name_html(to)),
                                _ => format!("{part} is moved out"),
                            };
                            lines.push(line);
                        }
                    } else {
                        let exact_transfer = b.at.and_then(|at| {
                            let at = format!("{at:?}");
                            self.body.model.arrow_records.iter().find(|r| r.at.as_ref() == Some(&at)
                                && matches!(&r.arrow, Arrow::Move { from, .. } | Arrow::Return { from, .. } if from == name))
                        });
                        let aggregate = exact_transfer.and_then(|r| r.destination_label.clone());
                        let exact_destination = exact_transfer.and_then(|r| match &r.arrow {
                            Arrow::Return { .. } => Some("the caller".to_owned()),
                            Arrow::Move { to, .. } => aggregate.clone().or_else(|| shown(to)),
                            _ => None,
                        });
                        let to = self.arrows_at(b.row).filter(mine).find_map(|a| match a {
                            Arrow::Return { .. } => Some("<return>".to_owned()),
                            Arrow::Move { to, .. } => shown(to),
                            _ => None,
                        }).or_else(|| after_cell.and_then(|c| c.why.iter().find_map(|w| match w {
                            Why::Moved { to } => shown(to),
                            _ => None,
                        }))).or(aggregate).or_else(|| self.macro_or_callee(b.row, AnnKind::Move).map(|(c, _)| c));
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
                            (_, None) if exact_destination.is_some() => format!("{n}'s {res} is moved to {}", styled_name_html(exact_destination.as_ref().unwrap())),
                            _ => hm::event_dot_move_to(name, self.rap.holds_value()),
                        });
                    }
                }
                Fx::Copy if self.body.model.transfers.iter().any(|t| t.source_side && t.how == "copy"
                    && b.at == Some(t.at) && self.place.locals.contains(&t.local) && t.column == *name) => {
                    // The exact source/component clause below replaces the
                    // generic whole-column copy sentence, especially for *r.f.
                    events.push("duplicate");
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
                        if r.at == b.at.map(|at| format!("{at:?}")) && b.at.is_some() && r.from_columns.contains(name) {
                            if let Some(label) = payload_source(self.body, &r.arrow) { return Some(label); }
                        }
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
                        // A propagated Copy effect alone does not identify
                        // a value arriving in this column (e.g. a pattern's
                        // discriminant read). Retain only certified receipts.
                        if !destination_copy && !whole_copy && !component_copy { continue; }
                        events.push("copy");
                        let from = self.arrows_at(b.row).find_map(|a| match a {
                            Arrow::Copy { from, to, .. } if to == name => {
                                let f = shown(from)?;
                                self.body.model.places.contains_key(&f).then_some(f)
                            }
                            _ => None,
                        });
                        if component_copy {
                            if destination_copy && !(reassigned_val && before.is_some_and(has_value)) {
                                lines.push(hm::event_dot_acquire_copyable(name));
                            }
                            lines.push(format!("A value is copied for a component of {n}"));
                        } else if destination_copy {
                            if reassigned_val && before.is_some_and(has_value) {
                                lines.push(match from {
                                    Some(f) if whole_copy => hm::event_dot_copyable_assign_copy(name, &f),
                                    _ => hm::event_dot_copyable_assign(name),
                                });
                            } else {
                                lines.push(hm::event_dot_acquire_copyable(name));
                            }
                        } else {
                            // MIR can use Copy while transferring a reference
                            // that isn't language-level Copy. State the receipt.
                            lines.push(format!("{n} is given a value"));
                        }
                    }
                }
                Fx::Borrow => {
                    let mut lends = Vec::new();
                    for a in self.arrows_at(b.row) {
                        if let Arrow::Borrow { lender, holder, kind, .. } = a {
                            if shown(lender).as_deref() == Some(name.as_str()) {
                                let (target, value_type) = arrow_borrow_facts(self.body, self.table, a,
                                    after_cell.or(before_cell).and_then(|c| c.local), name);
                                let kind = LoanKind::from_fact(kind);
                                if !lends.iter().any(|(_, k, t, _)| *k == kind && *t == target) {
                                    lends.push((holder.clone(), kind, target, value_type));
                                }
                            }
                        }
                    }
                    if lends.is_empty() {
                        for a in self.arrows_at(b.row) {
                            if let Arrow::Return { from, .. } = a {
                                if shown(from).as_deref() == Some(name.as_str()) {
                                    let kinds: BTreeSet<_> = self.body.model.arrow_records.iter()
                                        .filter(|r| r.arrow == *a).filter_map(|r| match r.transfer_kind() {
                                            TransferKind::Borrow(kind) => Some(kind), _ => None,
                                        }).collect();
                                    if let Some(&kind) = kinds.first().filter(|_| kinds.len() == 1) {
                                        let (target, ty) = arrow_borrow_facts(self.body, self.table, a, local, name);
                                        if !lends.iter().any(|(_, k, _, _)| *k == kind)
                                            && (self.rap.is_ref() || target == BorrowTarget::Value) {
                                            lends.push(("the caller".to_owned(), kind, target, ty));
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
                            Some((*kind, staged_branch_result(a).map(|_| staged.clone()),
                                arrow_borrow_facts(self.body, self.table, a, None, lender).1)),
                        _ => None,
                    });
                    for (holder, kind, target, value_type) in lends.iter().cloned() {
                        let mutable = kind.exclusive();
                        let through = target == BorrowTarget::Referent;
                        events.push(if mutable { "mutable_lend" } else { "static_lend" });
                        // (E0501: neither r nor *r can be used while the
                        // capture is live. The typed lend below names the
                        // referent; this names the captured place itself.)
                        if kind == LoanKind::Unique {
                            lines.push(format!("{n} is captured by a unique immutable borrow in {}; other code cannot use {n} while this capture is live", styled_name_html(&holder)));
                        }
                        if self.arrows_at(b.row).any(|a| matches!(a, Arrow::Borrow { lender, holder: h, kind: k, .. }
                            if shown(lender).as_deref() == Some(name.as_str()) && *h == holder && LoanKind::from_fact(k) == kind) && staged_branch_result(a).is_some())
                        {
                            lines.push(hm::event_dot_lend_typed(name, &holder, kind, target, value_type, true));
                            continue;
                        }
                        if kind == LoanKind::Unique {
                            lines.push(hm::event_dot_lend_typed(name, &holder, kind, target, value_type, false));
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
                            let borrowed = if self.rap.is_ref() && through { format!("the value reached through {n}") }
                                else { format!("{n}'s {res}") };
                            lines.push(if mutable { format!("{borrowed} is {how} borrowed by {what}; {n} can't be used while the borrow is live") }
                                else { format!("{borrowed} is {how} borrowed by {what}; {n} is read-only while the borrow is live") });
                            continue;
                        }
                        let calls: BTreeSet<_> = self.body.model.arrow_records.iter().filter(|r|
                            matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                                if *row == b.row && shown(lender).as_deref() == Some(name.as_str())
                                    && *h == holder && LoanKind::from_fact(k) == kind))
                            .flat_map(|r| r.call.iter().chain(r.loan
                                .and_then(|id| self.table.loan(self.body.function, id))
                                .and_then(|loan| loan.to_call.as_ref()))).collect();
                        let by = self.macro_or_callee(b.row, AnnKind::Lend { mutable }).map(|(c, _)| c)
                            .or_else(|| (calls.len() == 1).then(|| format!("the call {}()", calls.first().unwrap().trim_end_matches("()"))))
                            .or_else(|| shown(&holder)).unwrap_or_else(|| "a reference".to_owned());
                        if self.rap.is_ref() {
                            if matches!(target, BorrowTarget::Unknown | BorrowTarget::Projected) {
                                lines.push(hm::event_dot_lend_typed(name, &by, kind, target, value_type, false));
                            } else if through {
                                lines.push(hm::event_dot_lend_through_ref(name, &by, mutable, self.rap.is_mutref(), value_type.is_none_or(|t| !t.resource)));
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
                    if let Some((kind, staged, borrowed_type)) = hold {
                        let kind = LoanKind::from_fact(kind);
                        let mutable = kind.exclusive();
                        events.push(if mutable { "mutable_borrow" } else { "static_borrow" });
                        let pointee_value = self.table.column_value_type(self.body.function, name, local).and_then(|t| t.referent_resource).map(|r| !r);
                        if !self.rap.is_ref() && !self.rap.is_closure() && staged.is_none() { continue; }
                        lines.push(if let Some(lenders) = staged {
                            hm::event_dot_branch_value_borrows(name, &lenders, mutable)
                        } else if self.rap.is_closure() {
                            let lenders: BTreeSet<_> = self.arrows_at(b.row).filter_map(|a| match a {
                                Arrow::Borrow { holder, lender, kind: k, .. } if holder == name && LoanKind::from_fact(k) == kind => shown(lender),
                                _ => None,
                            }).collect();
                            let how = match kind { LoanKind::Mutable => "mutable", LoanKind::Unique => "unique immutable", _ => "shared" };
                            let from = lenders.iter().map(|l| styled_name_html(l)).collect::<Vec<_>>().join(", ");
                            if from.is_empty() { format!("Closure {n} captures a {how} reference") }
                            else { format!("Closure {n} captures a {how} reference to {from}") }
                        } else {
                            match borrowed_type.map(|t| !t.resource).or(pointee_value) {
                                Some(value) if mutable => hm::event_dot_mut_borrow(name, value),
                                Some(value) => hm::event_dot_static_borrow(name, value),
                                None => format!("{n} holds a {} reference", if mutable { "mutable" } else { "shared" }),
                            }
                        });
                    } else if !reference_receipt && lends.is_empty() && before.is_some_and(has_value) {
                        let exclusive = after_cell.is_some_and(|c| c.lent.iter().any(|l| LoanKind::from_fact(l.kind).exclusive()));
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
                Fx::HoldEnd => {
                    // HoldEnd is an exact NLL proof that this holder stops
                    // carrying the loan while the loan itself continues.
                    // In particular, returning or passing a reference on is
                    // never a release of its referent. The loans and this
                    // column's role are the model boundary's `loan_ends`.
                    let stopped = &b.loan_ends.stopped;
                    if stopped.is_empty() {
                        // The model attached an end, but cannot identify this
                        // column's role. Preserve the endpoint without guessing.
                        events.push("borrow_end");
                        lines.push("A holder stops keeping this loan live; the loan continues through another holder".to_owned());
                        continue;
                    }
                    // (No value check before the row: a binding can receive
                    // a reference and hand it on on one row, `Some(x) => x`.)
                    // (Who keeps the loan live: the fact's continuing places,
                    // from its release records.)
                    let records: Vec<_> = self.body.model.arrow_records.iter().filter(|r| r.hold_end
                        && b.sample.is_some_and(|sample| r.release_samples.contains(&sample))
                        && r.loan.is_some_and(|loan| stopped.contains(&loan))).collect();
                    let continuing: BTreeSet<_> = records.iter().flat_map(|r| &r.continuing_holders).collect();
                    let continuation = if records.iter().any(|r| r.continuing_iterator) {
                        "The borrow stays live in the loop's iterator.".to_owned()
                    } else if !continuing.is_empty() {
                        let holders = continuing.iter().map(|h| styled_name_html(h)).collect::<Vec<_>>().join(" or ");
                        format!("The borrow checker keeps the loan live while {holders} is in use.")
                    } else {
                        "The loan continues through another holder.".to_owned()
                    };
                    let what = match before_cell.or(after_cell).and_then(|c| c.reference_type) {
                        Some(ty) if ty.mutable => "its mutable reference",
                        Some(_) => "its shared reference",
                        None => "this loan",
                    };
                    events.push("hold_end");
                    lines.push(format!("{n} stops using {what}. {continuation}"));
                }
                Fx::BorrowEnd => {
                    // (Folded: the note states this occurrence on this row. A
                    // note drawn on another row, the loop head for a loop
                    // iterator's exit, leaves this dot to state the end.)
                    let folded = self.body.model.release_notes.iter().any(|note|
                        b.sample.is_some_and(|sample| note.samples.contains(&sample)) && arrow_row(&note.arrow) == b.row
                        && matches!(&note.arrow, Arrow::Release { holder, lender, .. }
                            if holder.as_ref() == Some(name) || matches!(lender, Some(Lender::Column(l) | Lender::Deref(l)) if l == name)));
                    let retained = self.body.model.arrow_records.iter().any(|rec|
                        b.sample.is_some_and(|sample| rec.release_samples.contains(&sample))
                        && matches!(&rec.arrow, Arrow::Release { holder, lender, .. }
                            if holder.as_ref() == Some(name) || matches!(lender, Some(Lender::Column(l) | Lender::Deref(l)) if l == name)));
                    if folded && !retained { continue; }

                    // The ended loans and this column's role in each are the
                    // model boundary's `loan_ends`; this sample's release
                    // records add the arrows' facts (the borrower, the loans
                    // still live after the end).
                    let releases: Vec<_> = self.body.model.arrow_records.iter().filter(|rec| !rec.hold_end
                        && b.sample.is_some_and(|sample| rec.release_samples.contains(&sample))).collect();
                    let held = &b.loan_ends.held;
                    let holder_side = !held.is_empty();
                    let lender_side = !b.loan_ends.lent.is_empty();
                    if !holder_side && !lender_side {
                        // The end can be attached to a parameter or projected
                        // base without a proven live holder. State the exact
                        // loan's end without inventing a holder or freeing all
                        // other loans of this place.
                        let stated = lines.len();
                        for rec in releases.iter().filter(|r| r.release_columns.contains(name)) {
                            let kind = rec.loan.and_then(|loan| self.table.loan(self.body.function, loan))
                                .and_then(hm::loan_kind_word).map_or(String::new(), |k| format!(" {k}"));
                            events.push("loan_end");
                            lines.push(format!("This{kind} borrow ends here; that loan no longer restricts access. Ending the borrow does not move the borrowed data."));
                        }
                        if lines.len() == stated {
                            // The model attached an end, but cannot identify this
                            // column's role. Preserve the endpoint without guessing.
                            events.push("borrow_end");
                            lines.push("A borrow ends here".to_owned());
                        }
                    }
                    let holder_live = before.is_some_and(has_value);
                    if holder_live && holder_side {
                        let kinds: BTreeSet<_> = held.iter().map(|id| self.body.loan_kinds.get(id).copied().unwrap_or(LoanKind::Unknown)).collect();
                        let mutable = !kinds.is_empty() && kinds.iter().all(|kind| kind.exclusive());
                        events.push(if mutable { "mutable_die" } else if kinds == BTreeSet::from([LoanKind::Shared]) { "static_die" } else { "borrow_end" });
                        let end = if kinds.len() != 1 || kinds.contains(&LoanKind::Unknown) {
                            format!("{n}'s borrow ends here")
                        } else if kinds.contains(&LoanKind::Unique) {
                            format!("{n}'s unique borrow ends here")
                        } else if mutable { hm::event_dot_mut_return(name) } else { hm::event_dot_static_return(name) };
                        lines.push(if held.iter().any(|id| b.loan_ends.conditional.contains(id)) {
                            format!("On an outgoing branch, {end}")
                        } else { end });
                    }
                    if lender_side {
                        let first_lender_line = lines.len();
                        let lent = &b.loan_ends.lent;
                        let kinds: BTreeSet<_> = lent.iter().map(|id| self.body.loan_kinds.get(id).copied().unwrap_or(LoanKind::Unknown)).collect();
                        let mutable = !kinds.is_empty() && kinds.iter().all(|kind| kind.exclusive());
                        events.push(if mutable { "mutable_reacquire" } else if kinds == BTreeSet::from([LoanKind::Shared]) { "static_reacquire" } else { "borrow_reacquire" });
                        let lender_releases: Vec<_> = releases.iter().filter(|rec| rec.loan.is_some_and(|loan| lent.contains(&loan))
                            && matches!(&rec.arrow, Arrow::Release { lender: Some(Lender::Column(l) | Lender::Deref(l)), .. } if l == name)).collect();
                        let dead_holder = lender_releases.iter().find_map(|rec| match &rec.arrow {
                            Arrow::Release { holder: Some(h), loan, .. }
                                if !holder_live_at(self.body, h, b.row)
                                    && !self.arrows_at(b.row).any(|a| matches!(a, Arrow::Borrow { lender: ln, holder: hh, .. } if hh == h && shown(ln).as_deref() == Some(name.as_str()))) => Some((h.clone(), *loan)),
                            _ => None,
                        });
                        // (With no record, the table's cell after the end says
                        // whether another loan of this column is still live.)
                        let still_restricted = lender_releases.iter().any(|rec| !rec.release_remaining.is_empty())
                            || lender_releases.is_empty() && after_cell.is_some_and(|c| c.lent.iter().any(|l| !lent.contains(&l.loan)));
                        if kinds.len() != 1 || kinds.contains(&LoanKind::Unknown) || kinds.contains(&LoanKind::Unique) {
                            let kind = if kinds.contains(&LoanKind::Unique) && kinds.len() == 1 { "unique " } else { "" };
                            lines.push(format!("A {kind}borrow of {n} ends here"));
                        } else if still_restricted {
                            lines.push(format!("At this borrow end, another loan of {n} is still live."));
                        } else if self.rap.is_ref() {
                            let facts: BTreeSet<_> = lent.iter().map(|id| {
                                self.table.loan(self.body.function, *id).map(|info|
                                    (info.target_for(local, name), info.borrowed_type))
                            }).collect();
                            let (target, value_type) = if facts.len() == 1 {
                                facts.first().copied().flatten().unwrap_or((BorrowTarget::Unknown, None))
                            } else { (BorrowTarget::Unknown, None) };
                            let borrowers: BTreeSet<_> = lender_releases.iter().filter_map(|rec| match &rec.arrow {
                                Arrow::Release { holder, .. } => holder.as_deref().and_then(shown),
                                _ => None,
                            }).collect();
                            let mut borrower = (borrowers.len() == 1).then(|| borrowers.first().unwrap().clone());
                            let still_lent = after_cell.is_some_and(|c| !c.lent.is_empty());
                            if borrower.is_none() && !still_lent {
                                // (The ended loans' MIR call: the one call each
                                // was passed to, when they agree.)
                                let calls: BTreeSet<_> = lent.iter().filter_map(|id| self.table.loan(self.body.function, *id)
                                    .and_then(|info| info.to_call.clone())).collect();
                                borrower = lender_releases.iter().find_map(|rec| rec.call.clone())
                                    .or_else(|| (calls.len() == 1).then(|| calls.first().unwrap().trim_end_matches("()").to_owned()));
                            }
                            match target {
                                BorrowTarget::Referent => lines.push(hm::event_dot_reacquire_through_ref(name, borrower.as_ref(), mutable, self.rap.is_mutref(), value_type.is_none_or(|t| !t.resource))),
                                BorrowTarget::BindingSlot if mutable => lines.push(hm::event_dot_mut_reacquire_ref_var(name)),
                                BorrowTarget::BindingSlot => lines.push(hm::event_dot_static_reacquire_ref_var(name)),
                                _ => lines.push(format!("A borrow of {n} ends here")),
                            }
                        } else {
                            lines.push(if mutable { hm::event_dot_mut_reacquire(name, self.rap.holds_value()) }
                                else { hm::event_dot_static_reacquire(name, self.rap.holds_value()) });
                        }
                        let lent_at = |h: &str| self.body.model.arrows.iter().filter_map(|a| match a {
                            Arrow::Borrow { lender, holder, row, .. } if lender == name && holder == h && *row <= b.row => Some(*row),
                            _ => None,
                        }).max();
                        if let Some((h, loan_id)) = dead_holder.filter(|(_, id)| !b.loan_ends.conditional.contains(id)) {
                            if let Some(last) = holder_last_use(self.body, &h, b.row) {
                                lines.push(format!("This borrow of {n} ended here (its holder {} was last used at L{last})", styled_name_html(&h)));
                            } else if let Some(lent) = lent_at(&h) {
                                lines.push(format!("This borrow of {n} ended here (it was lent to {} at L{lent})", styled_name_html(&h)));
                            } else if let Some(line) = self.table.loan_line(self.body.function, loan_id) {
                                lines.push(format!("This borrow of {n}, from L{line}, ended here"));
                            }
                        }
                        if lent.iter().any(|id| b.loan_ends.conditional.contains(id)) {
                            for line in &mut lines[first_lender_line..] {
                                *line = format!("On an outgoing branch, {line}");
                            }
                        }
                    }
                }
                Fx::Repoint => { events.push("acquire"); lines.push(format!("{n} is given another reference")); }
                Fx::Drop if !b.drops.iter().any(|d| d.at_reassign) || moved_here || deref_write_here || !before.is_some_and(has_value) || events.contains(&"move") => {}
                Fx::Drop if self.rap.is_ref() => {}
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
                        let how = b.drops.iter().find(|d| d.at_reassign).map(|d| d.how);
                        let flagged = b.drops.iter().any(|d| d.at_reassign && d.flag);
                        let box_emptied = before_cell.is_some_and(|c| {
                            c.parts.as_ref().is_some_and(|p| p.moved.contains(&format!("*{name}")))
                        });
                        let partly = before_cell.is_some_and(|c| c.init == Init::Partly || titles::has_partial_move(c));
                        let can_draw_drop = before.is_some_and(|p| p.init == "own" && !p.partial);
                        if self.rap.holds_value() {
                            let condition = if flagged { " if initialized (a runtime drop flag decides)" } else { "" };
                            lines.push(format!("{n} gets a new value. Its previous value is dropped{condition}; any drop glue for its type runs here"));
                            if can_draw_drop { draw_drop = true; }
                        } else if box_emptied {
                            lines.push(hm::event_dot_owner_drop_at_reassign_box_contents_moved(name));
                            if can_draw_drop { draw_drop = true; }
                        } else if partly || how == Some("drops_rest") {
                            let flag = if flagged {
                                " A runtime drop flag tracks which parts still need to be dropped."
                            } else { "" };
                            lines.push(format!("{n} acquires ownership of a new resource. Rust drops the initialized parts of its previous value.{flag}"));
                            if can_draw_drop { draw_drop = true; }
                        } else if how == Some("drops_if_init") || before.is_some_and(|p| p.init == "maybe") {
                            let mut text = hm::event_dot_owner_drop_at_reassign_if_initialized(name, &self.rap.drop_note());
                            if flagged { text.push_str(" Rust tracks this with a runtime drop flag."); }
                            lines.push(text);
                            if can_draw_drop { draw_drop = true; }
                        } else if how != Some("nothing_to_drop") {
                            lines.push(hm::event_dot_owner_drop_at_reassign(name, &self.rap.drop_note()));
                            if can_draw_drop { draw_drop = true; }
                        }
                    }
                }
                Fx::ScopeEnd | Fx::StorageDead => {}
                Fx::ValueTransfer => { events.push("value_transfer"); }
                Fx::TempDrop => { events.push("temporary_drop"); lines.push("The temporary value is dropped here".to_owned()); }
            }
        }

        let early_exit = continues && (b.structure == "fn_exit" || b.effects.contains(&Fx::ScopeEnd))
            && !b.effects.contains(&Fx::StorageDead)
            || leaves_undivided;
        // Scope identity comes from the fact layer's MIR local and cleanup
        // edges. A declaration sharing a source row with a loop is still
        // outside that loop; source-line containment proves nothing.
        let scope_ends: Vec<_> = self.place.locals.iter().flat_map(|&local|
            self.body.scope_ends.for_place(local, name)).filter(|end| end.row == b.row
                || b.drops.iter().any(|drop| !drop.at_reassign && end.effect_locations.contains(&drop.occurrence.at))).collect();
        let exit_ends: Vec<_> = scope_ends.iter().copied().filter(|end| {
            let Some(site) = end.site else { return false };
            !end.optional_unwind
                && (end.inputs.iter().any(|input| matches!(input, crate::facts::ScopeInput::Exit(_)))
                    || self.body.exit_scope_locals.contains_key(&site.source_callsite().with_parent(None)))
                && !(end.unassigned && !end.has_value)
                && self.body.exit_scope_locals.get(&site.source_callsite().with_parent(None))
                    .is_none_or(|locals| !locals.is_disjoint(&self.place.locals))
        }).collect();
        let on_exit_row = self.body.exits.contains_key(&b.row);
        let path_end_only = b.structure == "fn_exit" && b.effects.is_empty()
            && on_exit_row && exit_ends.is_empty();
        let ends = !early_exit && !path_end_only && exit_ends.is_empty()
            && (b.structure == "fn_exit" || b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead))
                || b.effects.contains(&Fx::Drop) && !reassigned_val);
        if ends && !events.iter().any(|e| *e == "owner_drop_at_reassign") {
            let had_own_whole = before.is_some_and(|p| p.init == "own" && !p.partial) || before.is_none() && starts;
            let dropped_fact = b.effects.contains(&Fx::Drop) && !moved_here && drop_how != Some("nothing_to_drop");
            let local = self.place.locals.iter().copied().next().filter(|_| self.place.locals.len() == 1)
                .or_else(|| self.rap.owner_local());
            let needs_drop = self.table.column_needs_drop(self.body.function, name, local).unwrap_or(false);
            events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });

            let init_here = b.effects.contains(&Fx::Init) || events.iter().any(|e| matches!(*e, "acquire" | "init_ref_param"));
            let can_draw_drop = before.is_some_and(|p| p.init == "own" && !p.partial)
                || before.is_none() && starts && init_here && proj_moves.is_empty();
            if self.rap.is_static() {
                lines.push(hm::event_dot_static(name));
            } else if self.rap.is_ref() {
                lines.push(hm::event_dot_ref_go_out_of_scope(name));
            } else if drop_how == Some("nothing_to_drop") && needs_drop {
                let base = hm::event_dot_owner_go_out_of_scope(name);
                let reason = if scope_end.as_ref().is_some_and(|e| e.moved) || moved_here || before.is_some_and(|p| p.init == "moved") {
                    self.body.drops.moved(local, name, scope_end.as_ref().filter(|e| e.row == b.row).and(b.at), self.source_to_panel)
                } else if scope_end.as_ref().is_some_and(|e| e.unassigned) {
                    ": it is unassigned on this path".to_owned()
                } else {
                    ": no initialized payload remains on this path".to_owned()
                };
                if let Some(split) = local.and_then(|l| self.table.partial_drop(self.body.function, name, b.row, l, None)).filter(|p| !p.drops_resource) {
                    lines.push(hm::event_dot_partial_scope_drop(name, split, self.rap.drops_nothing(), self.table.is_box(self.body.function, name)));
                } else {
                    lines.push(format!("{base}. No resource is dropped{reason}."));
                }
            } else if generic_drop && dropped_fact {
                let base = hm::event_dot_owner_go_out_of_scope(name);
                let held = match drop_how {
                    Some("drops_rest") => "Any initialized part remaining here",
                    Some("drops_if_init") => "Any value still held here",
                    _ => "Its value",
                };
                let flag = if drop_how == Some("drops_if_init") { " A runtime drop flag allows the drop only if a value remains initialized." } else { "" };
                let note = self.rap.drop_note();
                let (holds, rest) = hm::split_drop_note(&note);
                lines.push(format!("{base}. {held}{holds} is dropped{rest} here if its concrete type needs drop.{flag}"));
                if can_draw_drop { draw_drop = true; }
            // (needs_drop without a resource proof: a trait object or an
            // unresolved alias may hold a no-drop value, G2.)
            } else if dropped_fact && needs_drop && self.rap.holds_value() && before.is_some_and(has_value) {
                let condition = if before.is_some_and(|p| p.init == "maybe") { " if it is initialized (a runtime drop flag decides)" } else { "" };
                lines.push(format!("{n} goes out of scope. Its value is dropped{condition}; any drop glue for its type runs here"));
                if can_draw_drop { draw_drop = true; }
            } else if self.rap.is_closure() {
                let captures = self.table.closure_captures(self.body.function, name).unwrap_or(0);
                if captures > 0 && dropped_fact && before.is_some_and(|p| p.init == "maybe") {
                    lines.push(hm::event_dot_closure_go_out_of_scope_maybe_moved(name, captures, false, true));
                    if can_draw_drop { draw_drop = true; }
                } else if captures > 0 && dropped_fact && (had_own_whole || init_here && proj_moves.is_empty()) {
                    lines.push(hm::event_dot_closure_go_out_of_scope(name, captures));
                    if can_draw_drop { draw_drop = true; }
                } else if captures > 0 && (moved_here || before.is_some_and(|p| p.init == "moved")) {
                    lines.push(format!("{}. No resource is dropped{}.", hm::event_dot_owner_go_out_of_scope(name), self.body.drops.moved(local, name, scope_end.as_ref().filter(|e| e.row == b.row).and(b.at), self.source_to_panel)));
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
            } else if dropped_fact && (drop_how == Some("drops_if_init") || before.is_some_and(|p| p.init == "maybe")) {
                let base = hm::event_dot_owner_go_out_of_scope(name);
                let flag = if drop_how == Some("drops_if_init") { "; a runtime drop flag allows the drop only if a value remains initialized" } else { "" };
                let note = self.rap.drop_note();
                let (holds, rest) = hm::split_drop_note(&note);
                lines.push(format!("{base}. Any initialized resource{holds} still held here is dropped{rest}{flag}."));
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
                if self.table.is_box(self.body.function, name) {
                    lines.push("The Box's heap allocation, if it has one, is freed here".to_owned());
                }
                if can_draw_drop { draw_drop = true; }
            } else {
                let base = hm::event_dot_owner_go_out_of_scope(name);
                // (a recorded move wins over the row's pre-binding Unassigned
                // state: a same-row binding then move is not "never assigned")
                // (With no drop glue in its MIR type, nothing would be
                // dropped anyway; the move is still why it holds nothing. A
                // Copy value is never moved out.)
                if (moved_here || before.is_some_and(|p| p.init == "moved")) && (needs_drop || !self.rap.is_copy_owner()) {
                    let reason = self.body.drops.moved(local, name, scope_end.as_ref().filter(|e| e.row == b.row).and(b.at), self.source_to_panel);
                    lines.push(if needs_drop { format!("{base}. No resource is dropped{reason}.") } else { format!("{base}. Nothing is dropped{reason}.") });
                } else if needs_drop && !init_here && before_cell.is_some_and(|c| c.init == Init::Unassigned) {
                    lines.push(format!("{base}. No resource is dropped: {n} was never assigned a value."));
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
        if let Some((part, to)) = self.part_moved_out(b) {
            events.push("move");
            let part = part.map(|p| format!("Part of {n}'s {res} ({})", styled_name_html(&p)))
                .unwrap_or_else(|| format!("Part of {n}'s {res}"));
            lines.push(match to {
                Some(to) => format!("{part} is moved to {}", styled_name_html(&to)),
                None => format!("{part} is moved out"),
            });
        }
        // An aggregate's fields receive their call results at its MIR store,
        // even when the calls appear on other rows of a multiline literal.
        // Anchor to that exact assignment; never search adjacent source rows.
        // (A macro's result has no arrow (`let v = vec![1];`, T2): its
        // bind states where the value comes from on its own row too.)
        if let Some(at) = b.at.map(|at| format!("{at:?}")) {
            for r in &self.body.model.arrow_records {
                let macro_result = r.from_call.as_deref().is_some_and(|c| c.ends_with('!'));
                if r.result_store.as_ref() != Some(&at) || arrow_row(&r.arrow) == b.row && !macro_result { continue; }
                let Arrow::Move { to, .. } = &r.arrow else { continue };
                if to != name || r.from_protocol.is_some() || r.staged_branch_result { continue; }
                if let Some(call) = &r.from_call {
                    lines.push(format!("{n} receives the value returned by {}", styled_name_html(call)));
                }
            }
            for receipt in &self.body.model.payload_borrows {
                if receipt.at == at && &receipt.column == name
                    && self.body.model.payload_borrows.iter().filter(|r| r.column == receipt.column).all(|r| r.label == receipt.label)
                {
                    let kind = if receipt.mutable { "mutably" } else { "immutably" };
                    lines.push(format!("{n} {kind} borrows {}", styled_name_html(&receipt.label)));
                }
            }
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
        }
        // Each exit has its own elaborated drop input. In particular, a
        // None edge has no payload, and two `?` operators on one row can
        // leave different resources to destroy. Do not use the merged
        // before-row permission to claim an unconditional destructor.
        if !exit_ends.is_empty() && (b.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead))
            || b.structure == "fn_exit") {
            for end in &exit_ends {
                let moved = end.moved.then(|| self.body.drops.moved_site(drop_local, name,
                    end.effect_locations.iter().next().copied().or(b.at), self.source_to_panel)).flatten();
                let needs_drop = self.table.column_needs_drop(self.body.function, name, self.column_key().local).unwrap_or(false);
                let (text, drops) = exit_scope_title(self.rap, end, needs_drop, generic_drop, moved);
                self.stated_ends.borrow_mut().push((b.row, (*end).clone()));
                let cond = match self.body.exits.get(&end.row).map(Vec::as_slice) {
                    Some([Exit::Try]) => match end.site.and_then(|site| self.body.exit_positions.get(&site)) {
                        Some((row, col)) => format!("On the early-return path through the `?` expression at L{row}:C{col}"),
                        None => "On an early-return path through `?` here".to_owned(),
                    },
                    Some([exit]) => exit.condition(end.row),
                    _ => "On this exit path".to_owned(),
                };
                let text = format!("{cond}, {text}");
                if !lines.contains(&text) { lines.push(text); }
                events.push(if !early_exit && !continues_on_drawing {
                    if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" }
                } else if drops { "exit_path_drop" } else { "exit_path_scope_end" });
                // A shared cleanup can also anchor a later model row.
                // Its repeated explanation is not another destruction:
                // keep the triangle on the source exit's own mark.
                draw_drop |= end.row == b.row && drops && b.effects.contains(&Fx::Drop) && !moved_here
                    && before.is_some_and(|p| p.init == "own" && !p.partial);
            }
        }
        if exit_ends.is_empty() && self.body.exits.get(&b.row).is_some_and(|exits|
            exits.as_slice() == [Exit::Return])
            && (b.structure == "fn_exit" || b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead)))
            && before.is_some_and(|p| p.init != "unassigned")
        {
            let cond = Exit::Return.condition(b.row);
            lines.push(format!("{cond}, {n} goes out of scope here"));
            events.push(if early_exit || continues_on_drawing { "exit_path_scope_end" }
                else if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });
        }
        // D13/T2: a closure call's result, where it has no bind of its own
        // (returned, or passed to another call), is stated on the written
        // call's mark: the dot of the closure called.
        for r in &self.body.model.arrow_records {
            if r.callable.as_deref() != Some(name.as_str()) || arrow_row(&r.arrow) != b.row { continue; }
            let how = if r.transfer_kind() == TransferKind::Copy { "copied" } else { "moved" };
            let text = match &r.arrow {
                Arrow::Return { .. } => format!("The caller receives the value {n}() returns"),
                Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to.ends_with("()") =>
                    format!("The value {n}() returns is {how} to {}", styled_name_html(to.trim_end_matches("()"))),
                _ => continue,
            };
            if !lines.contains(&text) { lines.push(text); }
        }
        // A transfer's own MIR occurrence determines the dot receiving its
        // clause. Do not borrow a same-row sibling's source or destination.
        for transfer in &self.body.model.transfers {
            if b.at != Some(transfer.at) || !self.place.locals.contains(&transfer.local)
                || transfer.column != *name { continue; }
            let text = transfer_title(self.body, transfer, &b.leg, exit_cond.as_deref());
            if !lines.contains(&text) { lines.push(text); }
        }
        (events, lines, draw_drop)
    }
}

/// Describe the value on this cleanup edge, after drop elaboration.
/// `needs_drop`: the place's MIR type has drop glue (the noun is the
/// typed rap's resource proof). `generic`: the place's type has a type
/// parameter, so whether a destructor runs depends on the concrete type.
/// `moved`: where the value was moved to, when that is known
/// (`DropFacts::moved_site`).
fn exit_scope_title(rap: &ResourceAccessPoint, end: &crate::facts::ScopeEnd, needs_drop: bool, generic: bool, moved: Option<String>) -> (String, bool) {
    use crate::facts::ScopeDrop;
    let n = styled_name_html(rap.name());
    let scope = format!("{n} goes out of scope here");
    if rap.is_ref() || !needs_drop {
        return (scope, false);
    }
    if end.fieldless_on_exit {
        return (format!("{scope}; no payload remains to drop (the selected variant has no fields)"), false);
    }
    if end.empty_after_refinement {
        return (format!("{scope}; no initialized resource remains to drop on this path"), false);
    }
    if matches!(end.effect, ScopeDrop::Remaining | ScopeDrop::Empty) {
        if let Some(partial) = &end.partial {
            let mut text = crate::svg_generator::hover_messages::event_dot_partial_scope_drop(
                rap.name(), partial, false, end.box_contents_need_drop.is_some());
            if end.effect == ScopeDrop::Empty && end.has_value {
                text = format!("{scope}; no payload remains to drop. {text}");
            }
            return (text, end.effect.runs());
        }
    }
    if generic && end.effect.runs() {
        let held = match end.effect {
            ScopeDrop::Remaining => format!("any initialized part remaining in {n}"),
            _ => format!("any value still held by {n}"),
        };
        let flag = if end.flag { " (a runtime drop flag decides)" } else { "" };
        return (format!("{scope}; {held} is dropped here if its concrete type needs drop{flag}"), true);
    }
    let note = rap.drop_note();
    let (holds, rest) = crate::svg_generator::hover_messages::split_drop_note(&note);
    let res = noun(rap);
    let detail = match end.effect {
        ScopeDrop::Whole if end.may_have_empty_variant => format!("{scope}; any {res}{holds} in its active variant is dropped here{rest}"),
        ScopeDrop::Whole => format!("{scope}; {n}'s {res}{holds} is dropped here{rest}"),
        ScopeDrop::Conditional => format!("{scope}; {n}'s {res}{holds} is dropped here if it is initialized (a runtime drop flag decides){rest}"),
        ScopeDrop::Remaining => format!("{scope}; the initialized parts of {n}'s {res}{holds} are dropped here{rest}"),
        ScopeDrop::ByPath => format!("{scope}; any {res}{holds} still held by {n} is dropped here{rest}"),
        ScopeDrop::Empty if end.unassigned => format!("{scope}; no {res} is dropped because it has no initialized value"),
        ScopeDrop::Empty if end.moved => match moved {
            Some(reason) => format!("{scope}; no {res} is dropped{reason}"),
            None => format!("{scope}; no {res} is dropped because its value was moved out"),
        },
        ScopeDrop::Empty => format!("{scope}; no payload remains to drop"),
        ScopeDrop::Storage | ScopeDrop::ExitStorage => scope,
    };
    (detail, end.effect.runs())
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

fn arrow_row(arrow: &Arrow) -> usize {
    match arrow {
        Arrow::Move { row, .. } | Arrow::Copy { row, .. } | Arrow::Borrow { row, .. } | Arrow::Release { row, .. } | Arrow::Return { row, .. } => *row,
    }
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
    let source_to_panel: BTreeMap<usize, usize> = display.iter()
        .filter_map(|(line, row)| Some((*line, rv_attrs::line_of(*row, &vd.panel_lines)?))).collect();
    let y_of = |line: usize| display.get(&line).map(|&row| (row, get_y_axis_pos(row)));
    let mut bottom = 0i64;
    let mut note_width = width;
    // Every dot drawn, by (function line, column) and y: arrows end on
    // dots (an arrow endpoint is a boundary of its place).
    let mut col_dots: BTreeMap<(usize, String, i64), Vec<i64>> = BTreeMap::new();
    let mut dot_ys: BTreeMap<(usize, String, i64, i64), i64> = BTreeMap::new();
    let mut col_lanes: BTreeMap<u64, BTreeSet<i64>> = BTreeMap::new();
    let mut dot_points: Vec<(i64, i64)> = Vec::new();
    let mut pending_dots: Vec<SingleDot> = Vec::new();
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
        let local = place.locals.iter().copied().next().filter(|_| place.locals.len() == 1);
        let typed = typed_rap(rap, &vd.state_table, body.function, local);
        let rap = &typed;
        let ctx = Ctx { body, table: &vd.state_table, rap, place, source_to_panel: &source_to_panel, stated_ends: Default::default(), cols: &body_cols };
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
        // (RV3_CONTRACT: each dot's boundaries, for the coverage check.)
        let recording = contract::enabled();
        let mut members: BTreeMap<(String, usize), Vec<&ModelBoundary>> = BTreeMap::new();
        for b in &place.boundaries {
            if !b.selection.is_dot() && !matches!(b.structure, "fork" | "join" | "fn_entry" | "fn_entry_field" | "fn_exit" | "cleanup") { continue; }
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
            // Several MIR paths can share one drawn leg. A cleanup on
            // one leaving path must not terminate that leg's continuing
            // path (including a successful `?` or the next loop step).
            let boundary_leg = drawn_leg(&relabel(&b.leg, b.row));
            let continues_on_drawing = place.legs.iter().any(|(leg, ivs)| ivs.iter().any(|iv|
                iv.to > b.row && has_value(&iv.state)
                    && drawn_leg(&relabel(leg, iv.from)) == boundary_leg));
            let (events, lines, draw_drop) = ctx.dot(b, starts, before, continues, continues_on_drawing,
                reassigned, leaves_undivided);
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
            if recording { members.entry((leg.clone(), b.row)).or_default().push(b); }
            let entry = at.entry((leg, b.row)).or_default();
            for e in events { if !entry.0.contains(&e) { entry.0.push(e); } }
            for l in lines { if !entry.1.contains(&l) { entry.1.push(l); } }
            entry.2 |= draw_drop;
        }
        // D10/D12: an end on an alternative path is stated on the lender,
        // without an arrow that would claim the live holder acts here.
        for note in &body.model.release_notes {
            let Arrow::Release { lender: Some(Lender::Column(lender) | Lender::Deref(lender)), loan, row, .. } = &note.arrow else { continue };
            if lender != rap.name() { continue; }
            let info = vd.state_table.loan(body.function, *loan);
            let kind = info.and_then(crate::svg_generator::hover_messages::loan_kind_word)
                .map_or(String::new(), |kind| format!(" {kind}"));
            let target = if matches!(&note.arrow, Arrow::Release { lender: Some(Lender::Deref(_)), .. }) {
                format!("the data behind {}", styled_name_html(lender))
            } else { styled_name_html(lender) };
            let target = info.and_then(|info| info.projected.as_ref())
                .map(crate::svg_generator::hover_messages::projected_place_html).unwrap_or_else(|| {
                    if info.is_some_and(|info| info.part_of.contains(lender)) { format!("a part of {target}") }
                    else { target }
                });
            let whose = match &note.arrow {
                Arrow::Release { holder: Some(holder), .. } if note.holder_proven => format!("{}'s", styled_name_html(holder)),
                _ => "the".to_owned(),
            };
            let line = format!("{}, {whose}{kind} borrow of {target} ends, so that loan no longer restricts access. Ending the borrow does not move the borrowed data.", note.condition);
            let leg = drawn_leg(&relabel(&note.leg, *row));
            let entry = at.entry((leg, *row)).or_default();
            if !entry.0.contains(&"conditional_release") { entry.0.push("conditional_release"); }
            if !entry.1.contains(&line) { entry.1.push(line); }
        }
        // Effects of values without columns, anchored to the proven source
        // place on the model's live leg. A closure-body mark explicitly
        // describes its capture, never the outer binding (D8).
        let mut extra = Vec::new();
        for (name, row, how) in &body.teaching.writes {
            if name != rap.name() { continue; }
            let n = styled_name_html(name);
            let text = match how {
                crate::facts::teaching::CaptureWrite::Value =>
                    format!("When this assignment in the closure body runs, it changes the closure's captured {n}"),
                crate::facts::teaching::CaptureWrite::Reference =>
                    format!("When this assignment in the closure body runs, it writes through the closure's captured reference to {n}"),
                crate::facts::teaching::CaptureWrite::ThroughValue =>
                    format!("When this assignment in the closure body runs, it changes the value reached through the closure's captured {n}; the capture itself is not reassigned"),
            };
            extra.push((*row, "closure_write", text));
        }
        for (name, row, how) in &body.teaching.guards {
            if name != rap.name() { continue; }
            use crate::facts::teaching::GuardEffect;
            let n = styled_name_html(name);
            let (event, text) = match how {
                GuardEffect::Write => ("guard_write", format!("This assignment changes the value reached through {n} using the RefMut guard's mutable reference; {n} itself is not reassigned")),
                GuardEffect::Drop => ("temporary_drop", format!("The temporary RefMut guard is dropped here, releasing its runtime mutable borrow obtained through {n}")),
                GuardEffect::ConditionalDrop => ("temporary_drop", format!("If initialized on this path, the temporary RefMut guard is dropped here, releasing its runtime mutable borrow obtained through {n}")),
            };
            extra.push((*row, event, text));
        }
        for (row, event, text) in extra {
            let leg = place.live.get(&row).map(|live| drawn_leg(&live.leg)).or_else(|| {
                let mut keys = at.keys().filter(|(_, r)| *r == row);
                let (leg, _) = keys.next()?;
                keys.next().is_none().then(|| leg.clone())
            });
            let Some(leg) = leg else { continue };
            let entry = at.entry((leg, row)).or_default();
            if !entry.0.contains(&event) { entry.0.push(event); }
            if !entry.1.contains(&text) { entry.1.push(text); }
        }
        // Every MIR reference store gets its own clause, including Copy
        // stores and compound updates whose only old mark was a read.
        for (write, leg) in body.writes.iter().filter(|(w, _)|
            w.column == *rap.name() && place.locals.contains(&w.local)) {
            // Use the model's path at the exact store occurrence. Its leg
            // may have been canonicalized differently from the source arm.
            let mut sites: BTreeSet<_> = place.boundaries.iter().filter(|b| b.at == Some(write.site.at))
                .map(|b| (b.leg.as_str(), b.row)).collect();
            if sites.is_empty() { sites.insert((leg.as_str(), write.site.row)); }
            for (leg, row) in sites {
                let drawn = drawn_leg(&relabel(leg, row));
                let conditional = leg_arms(leg).iter().any(|(branch, _)| !body.loop_heads.contains_key(branch));
                let entry = at.entry((drawn, row)).or_default();
                let text = crate::svg_generator::hover_messages::event_dot_reference_store(write, conditional);
                if !entry.0.contains(&"write_through_ref") { entry.0.push("write_through_ref"); }
                if !entry.1.contains(&text) { entry.1.push(text); }
            }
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
            let line = ctx.join_title(body.branch_hirs.get(*key).copied(), join, None);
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
        let mut trunk_runs: Vec<(usize, i64, usize, i64, State, Option<BTreeSet<String>>)> = Vec::new();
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
                    let seg_title = || stroke_title(body, vd, &body_cols, place, rap, &leg, p, state, &shown_state, &drawn_leg, entering.is_some(), gives_value);
                    if x1 != x {
                        let title = label.as_deref().map_or_else(&seg_title, |label| {
                            let path = crate::svg_generator::hover_messages::state_arm_split(label);
                            reference_lenders_at(body, &vd.state_table, place, rap, &leg, p, &body_cols)
                                .map_or_else(|| path.clone(), |ls| format!("{path} {}", titles::reference_lender_title(rap, &ls)))
                        });
                        parts.push((x1, y1, x, (y1 + half).min(y2), title, state.clone()));
                        top = (y1 + half).min(y2);
                    }
                    let bottom_y = if x2 != x { (y2 - half).max(top) } else { y2 };
                    if bottom_y > top { parts.push((x, top, x, bottom_y, seg_title(), state.clone())); }
                    if x2 != x {
                        // An arm's dot on its join row sits where this slant
                        // starts: the slant shows the state that dot leaves.
                        let out = at.contains_key(&(leg.clone(), q)).then(|| intervals.iter().filter(|iv| iv.from == q).last())
                            .flatten().map(|iv| iv.state.clone()).filter(has_value).unwrap_or_else(|| state.clone());
                        let out_title = || if out == *state { seg_title() } else {
                            stroke_title(body, vd, &body_cols, place, rap, &leg, q, &out, &state_of(rap, &out), &drawn_leg, false, false)
                        };
                        let title = match label.as_deref() {
                            // (with the state the dot left, where it changed)
                            Some(label) if out != *state => format!("{} {}", crate::svg_generator::hover_messages::state_arm_join(label), out_title()),
                            Some(label) => {
                                let path = crate::svg_generator::hover_messages::state_arm_join(label);
                                reference_lenders_at(body, &vd.state_table, place, rap, &leg, p, &body_cols)
                                    .map_or_else(|| path.clone(), |ls| format!("{path} {}", titles::reference_lender_title(rap, &ls)))
                            },
                            None => out_title(),
                        };
                        parts.push((x, bottom_y, x2, y2, title, out));
                    }
                    for (x1, y1, x2, y2, title, part_state) in parts {
                        let shown_part = state_of(rap, &part_state);
                        if recording {
                            let lines = (rv_attrs::line_of(r1, &vd.panel_lines).unwrap_or(p), rv_attrs::line_of(r2, &vd.panel_lines).unwrap_or(q));
                            contract::stroke(&ctx, kind, &leg, p, Some(&part_state), &shown_part, lines, hash, None);
                        }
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
                        let lenders = reference_lenders_at(body, &vd.state_table, place, rap, &leg, p, &body_cols);
                        trunk_runs.push((r1, y1, r2, y2, shown_state.clone(), lenders));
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
            let title = label.as_deref().map_or_else(
                || stroke_title(body, vd, &body_cols, place, rap, &parent, fork, &entry, &shown_state, &drawn_leg, false, false),
                |label| {
                    let path = crate::svg_generator::hover_messages::state_arm_split(label);
                    reference_lenders_at(body, &vd.state_table, place, rap, &parent, fork, &body_cols)
                        .map_or_else(|| path.clone(), |ls| format!("{path} {}", titles::reference_lender_title(rap, &ls)))
                },
            );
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
            if recording {
                let l = rv_attrs::line_of(r1, &vd.panel_lines).unwrap_or(fork);
                contract::stroke(&ctx, rv_attrs::BRANCH_LINE, leg, fork, Some(&entry), &shown_state, (l, l), hash, None);
            }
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
            if recording { contract::stop_bar(&ctx, rv_attrs::line_of(r, &vd.panel_lines).unwrap_or(row), hash); }
            let entry = ensure_owner_entry(output, if data.is_struct_group { data.owner as i64 } else { -1 });
            let panel = if data.is_struct_group && data.is_member { &mut entry.1 } else { &mut entry.0 };
            panel.dots.push_str(&render_stop_bar(rap.name(), hash, r, x_of(leg), y as f64, &title));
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
                    if recording {
                        let lines = (rv_attrs::line_of(r1, &vd.panel_lines).unwrap_or(p), rv_attrs::line_of(r2, &vd.panel_lines).unwrap_or(q));
                        let inactive = (!label.is_empty()).then_some(label.as_str());
                        contract::stroke(&ctx, rv_attrs::BRANCH_LINE, &leg, p, Some(&entry), &gray, lines, hash, inactive);
                    }
                    let title = if label.is_empty() {
                        let entry_state = state_of(rap, &entry);
                        stroke_title(body, vd, &body_cols, place, rap, &parent, fork, &entry, &entry_state, &drawn_leg, false, false)
                    }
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
        let mut run: Option<(usize, i64, usize, i64, State, Option<BTreeSet<String>>)> = None;
        let flush = |run: Option<(usize, i64, usize, i64, State, Option<BTreeSet<String>>)>, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>| {
            let Some((r1, y1, r2, y2, state, lenders)) = run else { return };
            if y2 - y1 < LINE_SPACE as i64 { return; }
            let mut pieces = Vec::new();
            if recording {
                let lines = (rv_attrs::line_of(r1, &vd.panel_lines).unwrap_or(r1), rv_attrs::line_of(r2, &vd.panel_lines).unwrap_or(r2));
                let rows = (source_line(r1), source_line(r2));
                contract::stroke(&ctx, rv_attrs::BRACKET, "", rows.0, None, &state, lines, hash, None);
            }
            append_reference_bracket(output, registry, &mut pieces, vd, &[], rap, data, (r1, r2), (y1, y2), &state,
                lenders.as_ref().map(|ls| titles::reference_lender_title(rap, ls)).as_deref());
        };
        for (r1, y1, r2, y2, state, lenders) in std::mem::take(&mut trunk_runs) {
            match &mut run {
                Some((_, _, end_r, end_y, st, sources)) if *end_y == y1 && std::mem::discriminant(st) == std::mem::discriminant(&state) => {
                    *end_r = r2; *end_y = y2;
                    // A bracket describes its entire run, including repoints.
                    // Unknown on any interval means unknown for the span.
                    if let (Some(all), Some(more)) = (sources.as_mut(), lenders) {
                        all.extend(more);
                    } else {
                        *sources = None;
                    }
                }
                _ => { flush(run.take(), output); run = Some((r1, y1, r2, y2, state, lenders)); }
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
            if recording {
                let line = rv_attrs::line_of(r, &vd.panel_lines).unwrap_or(row);
                contract::dot(&ctx, &vd.source_lines, &leg, row, line, hash, &events, members.get(&(leg.clone(), row)).map_or(&[][..], Vec::as_slice));
            }
            // An arm's dot on its fork row sits at the top of the arm's lane
            // (the end of the slant from the fork), on its join row at the
            // bottom (where the slant to the join starts).
            let y = match leg_arms(&leg).pop().and_then(|(branch, _)| body.branches.get(&branch).copied()) {
                Some((Some(fork), _)) if fork == row => row_y + LINE_SPACE / 3,
                Some((_, Some(join))) if join == row => row_y - LINE_SPACE / 3,
                _ => row_y,
            };
            bottom = bottom.max(y + 5);
            col_dots.entry((fn_line, rap.name().clone(), row_y)).or_default().push(x);
            if y != row_y { dot_ys.insert((fn_line, rap.name().clone(), row_y, x), y); }
            dot_points.push((x, y));
            pending_dots.push(SingleDot {
                fn_line,
                local: ctx.column_key().local,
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
                stated_ends: ctx.stated_ends.borrow().iter().filter(|(r, _)| *r == row).map(|(_, end)| end.clone()).collect(),
            });
        }
    }
    // A temporary has a MIR identity but usually no displayed column (D7).
    // G4 permits its destructor on a neighbouring mark at the fact's row.
    // If the row has no dot, give the statement its own note in the margin;
    // do not manufacture an owner or extend any variable's lifetime.
    for body in bodies {
        let mut scope_notes: BTreeMap<(usize, String), Vec<String>> = BTreeMap::new();
        for (local, name, end) in &body.drops.scope_notes {
            let Some((display_row, _)) = y_of(end.row) else { continue };
            let dot = pending_dots.iter().position(|d| d.fn_line == body.fn_line && d.local == Some(*local)
                && d.var == *name && d.row == display_row);
            // The existing triangle already states a whole-value drop, and
            // an exit dot states its own scope end, also when a shared
            // cleanup anchors it on another row.
            let column = |d: &&SingleDot| d.fn_line == body.fn_line && d.local == Some(*local) && d.var == *name;
            if pending_dots.iter().filter(column).any(|d| d.row == display_row && d.drop)
                && end.effect == crate::facts::schema::ScopeDrop::Whole { continue; }
            if pending_dots.iter().filter(column).any(|d| d.stated_ends.contains(end)) { continue; }
            let text = scope::scope_text(name, end, body.drops.generic(Some(*local)));
            let text = match end.site.and_then(|_| body.exits.get(&end.row)).map(Vec::as_slice) {
                Some([exit]) => format!("{}, {text}", exit.condition(*source_to_panel.get(&end.row).unwrap_or(&end.row))),
                _ => format!("On this path, {text}"),
            };
            if let Some(index) = dot {
                append_drop_note(&mut pending_dots, index, &text);
            } else {
                let lines = scope_notes.entry((end.row, name.clone())).or_default();
                if !lines.contains(&text) { lines.push(text); }
            }
        }
        // Some MIR drops (notably labeled-block exits and replacement
        // values) have no scope-end record or model boundary. State those
        // occurrences too, without inventing a scope-end or a reassignment.
        for (row, local, name, ev) in body.drops.named() {
            if body.drops.scope_notes.iter().any(|(l, n, end)| *l == local && n == name && scope::same_occurrence(end, ev)) { continue; }
            let Some((display_row, _)) = y_of(row) else { continue };
            let dot = pending_dots.iter().position(|d| d.fn_line == body.fn_line && d.local == Some(local)
                && d.var == name && d.row == display_row);
            let crate::facts::schema::Fact::Drop { how, early_exit, .. } = ev.fact else { continue };
            let column = |d: &&SingleDot| d.fn_line == body.fn_line && d.local == Some(local) && d.var == name;
            if pending_dots.iter().filter(column).any(|d| d.row == display_row && d.drop) && how == "drops" { continue; }
            if pending_dots.iter().filter(column).any(|d| d.stated_ends.iter().any(|end| scope::same_occurrence(end, ev)
                || end.effect_locations.contains(&ev.occurrence.at))) { continue; }
            let text = scope::named_text(name, ev, body.drops.generic(Some(local)));
            let text = match early_exit.and_then(|r| body.exits.get(&r)).map(Vec::as_slice) {
                Some([exit]) => format!("{}, {text}", exit.condition(*source_to_panel.get(&row).unwrap_or(&row))),
                _ => format!("On this path, {text}"),
            };
            if let Some(index) = dot {
                append_drop_note(&mut pending_dots, index, &text);
            } else {
                let lines = scope_notes.entry((row, name.to_owned())).or_default();
                if !lines.contains(&text) { lines.push(text); }
            }
        }
        let mut notes: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (row, ev) in body.drops.temporaries() {
            let crate::facts::schema::Fact::TempDrop { place, early_exit, .. } = &ev.fact else { continue };
            let row = early_exit.unwrap_or(row);
            // A RefMut guard's drop is already stated on its RefCell's dot
            // (with the runtime borrow it releases).
            if let Some((column, guard_row)) = body.teaching.guard_drops.get(&ev.occurrence.at) {
                let display_row = y_of(*guard_row).map(|(r, _)| r);
                if pending_dots.iter().any(|d| d.fn_line == body.fn_line && d.var == *column && Some(d.row) == display_row
                    && d.events.contains(&"temporary_drop")) { continue; }
            }
            let Some(mut text) = scope::temporary_text(ev, body.drops.generic(Some(place.local))) else { continue };
            if let Some([exit]) = early_exit.and_then(|r| body.exits.get(&r)).map(Vec::as_slice) {
                text = format!("{}, {}", exit.condition(*source_to_panel.get(&row).unwrap_or(&row)), text.replacen("On this path, ", "", 1));
            }
            let lines = notes.entry(row).or_default();
            if !lines.contains(&text) { lines.push(text); }
        }
        for (row, texts) in notes {
            let Some((display_row, _)) = y_of(row) else { continue };
            if let Some(index) = pending_dots.iter().position(|d| d.fn_line == body.fn_line && d.row == display_row) {
                for text in texts { append_drop_note(&mut pending_dots, index, &text); }
                // This is a neighbouring temporary's destructor, not a drop
                // of the variable carrying the explanatory text.
            } else {
                scope_notes.entry((row, String::new())).or_default().extend(texts);
            }
        }
        // A statement note has no ownership stroke. Keep each named place's
        // identity and allocate margin space rather than overlapping a column.
        let mut margin: BTreeMap<usize, Vec<(String, Vec<String>)>> = BTreeMap::new();
        for ((row, name), texts) in scope_notes { margin.entry(row).or_default().push((name, texts)); }
        for (row, entries) in margin {
            let Some((display_row, y)) = y_of(row) else { continue };
            for (index, (name, texts)) in entries.iter().enumerate() {
                if contract::enabled() {
                    let line = rv_attrs::line_of(display_row, &vd.panel_lines).unwrap_or(row);
                    contract::statement_note(body.fn_line, line, name);
                }
                let title = texts.join("&lt;br&gt;");
                let x = width + 12 + index as i32 * 18;
                let rv = Rv::new("note").var(name).row(display_row).attrs();
                let svg = format!("<text x=\"{x}\" y=\"{}\" class=\"tooltip-trigger\"{rv} data-tooltip-text=\"{title}\">◆</text>", y + 4);
                ensure_owner_entry(output, -1).0.dots.push_str(&svg);
                note_width = note_width.max(x + 12);
                bottom = bottom.max(y + 5);
            }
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
    (bottom.max(painted.ceil() as i64), width.max(note_width))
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
