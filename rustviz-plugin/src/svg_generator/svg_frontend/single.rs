//! The single-source renderer (#1966; the only renderer since the flip, D38).
//!
//! Draws a timeline panel from the fact layer's `DrawModel` (plus the
//! walk's labels and annotations): strokes are the model's intervals,
//! dots its boundaries, arm columns its per-place forks, arrows its
//! arrows, and the text comes from sentence templates over the boundary's
//! effects with the walk's syntax-only ingredients (`annotations.rs`).
//! It runs for every rendering: there is no other renderer to fall back to.
//!
//! It still reads these walk (2.x) inputs, which later rounds retire
//! (CR52):
//! - the RAPs of the walk's registration: a column's name, kind and flags,
//!   and `ResourceAccessPoint::drop_note` where the model has no drop note
//!   for the column's local (`BodyModel::drop_notes`, CR21, comes first);
//! - the function columns (`functions`, over `vd.external_events`);
//! - `vd.row_layout.reference_arguments`, `mem_transfers` and
//!   `call_store_notes`, keyed by the walk's event ids;
//! - the code panel's rows, which `place_external_events`
//!   (`svg_generation.rs`) lays out from the walk's events.
//!
//! It doesn't read `event_order`'s binding, the `end_placement` producers
//! or the anchor lookups.
//!
//! Layout reuses the default's rows (the code panel's row map) and column
//! positions (`compute_column_layout`), and the SVG primitives
//! (`append_line`, the dot and arrow markup, `Rv` attributes), so element
//! ids keep the `col@L{row}:{kind}:{detail}` scheme.

use crate::facts::draw_model::{BranchId, Leg};
use crate::facts::schema::{BodyKind, DropHow};
use rustc_middle::mir::Location;
use crate::facts::graph_lines::lines::Falls;
use crate::row_space::{ModelRow, RowOf, SvgRow, SvgRows};
use std::collections::{BTreeMap, BTreeSet};
use super::*;
use crate::facts::effects::{EffectId, EffectKind as Fx};
use crate::facts::draw_model::{Arrow, Endpoint, BodyModel, CellRef, Lender, ModelBoundary, };
use crate::facts::table::{FunctionStart, ObservedCell, RowPlanColumn, StateTable};
use crate::facts::{SegmentPoint, PlaceId};
use super::titles::{self, ColumnIndex};
use super::super::rv_attrs::{Identity, Stands};
use super::super::statement::{Clause, PathQualifier, Statement, StmtKind, strip_html_spans};
use crate::facts::place_wording::PlacePhrase;
use crate::facts::semantics::{LoanKind, TransferKind};
use crate::facts::draw_model::sites::{EffectIx, PlaceIx, SiteId, SiteOrigin};

#[path = "single/render.rs"]
mod render;
#[path = "single/dot.rs"]
mod dot;

/// clos1: closures drawn inline in the body they are written in.
#[path = "closure_inline.rs"]
pub(crate) mod closure_inline;

#[path = "scope.rs"]
pub(crate) mod scope;

pub(crate) struct SingleBody {
    /// Its columns from the control-flow graph (`RV3_GRAPH_LINES=1`).
    pub graph: crate::facts::graph_lines::marks::Lines,
    flow: std::rc::Rc<crate::facts::claims::fam2::Operands>,
    pub(crate) selection: crate::facts::selection::Selection,
    named_shared_returns:BTreeSet<Location>,
    pub drops: scope::DropFacts,
    pub fn_line: usize,
    pub closing_line: usize,
    pub function: FunctionStart,
    pub model: BodyModel,
    /// Each branch's arm names as the default's arm texts use them
    /// ("If", "Else", a match arm's pattern), by branch key.
    pub arm_labels: BTreeMap<BranchId, Vec<String>>,
    /// Branches (keyed as `arm_labels`) a macro's expansion writes, not the student.
    pub macro_branches: BTreeSet<BranchId>,
    /// Committed switch edges dominating each MIR block, outer first.
    pub required_arms: BTreeMap<rustc_middle::mir::BasicBlock, Leg>,
    /// CR23: the parts of a plain `if` condition's `&&`/`||` (not a let
    /// chain's), whose effects are said under their part's words; intR12
    /// (D58.3), vfix5: also of any other `&&`/`||`, whatever its value
    /// goes to. By location, the words.
    pub condition_parts: BTreeMap<rustc_middle::mir::Location, String>,
    /// tr3 (D22): the binding a `?` gives its success value to (the
    /// desugaring's `Continue(val)`), by MIR local: the `?`'s operand as
    /// written, and what the value is in the operand's type ("Ok value");
    /// D42: and the call the operand is, as its logo names it (`parse` of
    /// `s.parse::<i32>()?`), when it is one.
    pub try_payloads:
        BTreeMap<rustc_middle::mir::Local, (String, &'static str, Option<String>, Option<Location>, bool)>,
    /// The HIR ids a boundary's effect sits in, from its MIR location
    /// outward to the statement (`annotations::effect_ancestors`), by
    /// (place, row). An adapter: `ModelBoundary` has the location only.
    pub boundary_hirs: BTreeMap<(String, usize), Vec<rustc_hir::HirId>>,
    /// Every loan's typed kind, including incoming and untracked loans.
    /// A release's kind is its loan's, never the binding's mutability.
    pub loan_kinds: BTreeMap<usize, LoanKind>,
    /// F3 (cn2): where each part of an operand moved into a temporary
    /// aggregate goes (`ComponentDest`).
    pub component_dests: Vec<crate::facts::ComponentDest>,
    /// F8 (cn2, D46.3): the normal-route drops of the closures written in
    /// this body, which have no panel of their own (set by the driver).
    pub closure_drops: Vec<ClosureDrop>,
    /// clos1: what the code of the closures written in this body (and drawn
    /// inline) does to the variables they capture, drawn on those
    /// variables' columns (set by the driver, `closure_inline::capture_marks`).
    pub capture_marks: Vec<closure_inline::CaptureMark>,
    /// clos1: for a closure drawn inline, the frame around its rows (set by
    /// the driver, `closure_inline::frame`).
    pub closure_frame: Option<closure_inline::ClosureFrame>,
    /// clos1: a closure drawn inline that is created only in code that
    /// never runs: its code never runs either.
    pub never_created: bool,
    pub let_else_stores: Vec<crate::facts::notes::LetElseStore>,
    pub loop_notes: Vec<crate::facts::notes::LoopNote>,
    /// The transfers (by MIR location) whose value is read from a static,
    /// with the static's path.
    pub static_sources: BTreeMap<rustc_middle::mir::Location, String>,
    /// agg3 (D83): each store of a reference into a static, by MIR
    /// location, with the static's path (`static_reference_stores`).
    pub static_reference_stores: BTreeMap<rustc_middle::mir::Location, String>,
    /// tr2: the parameters a `_` pattern takes (`fn consume(_: T)`): the
    /// argument arrives from the caller but binds no name, so no column
    /// draws it. Its position (1-based), what its header note says, and
    /// the argument's event kind (D58.1: for a ƒ drawn for its call).
    pub wild_params: Vec<(usize, String, &'static str)>,
    /// D19: per borrow (its location and holder) whose holder is an operator's
    /// call (`deref()`, `eq()`, `index()`): the method and the expression
    /// written for it, if any. Likewise per move or copy into such a call.
    pub operator_borrows_at: BTreeMap<(Location, Endpoint), (String, Option<String>)>,
    /// Where each local's scope can end at runtime (running blocks, no
    /// cleanup): its `StorageDead`s and `Drop`s, and for a parameter each
    /// `Return`. A call that never returns, or a loop nothing leaves, runs
    /// none of those after it.
    pub scope_end_sites: BTreeMap<rustc_middle::mir::Local, BTreeSet<rustc_middle::mir::Location>>,
    /// Each local's `StorageLive`s in the blocks that run: where a new
    /// lifetime of it starts.
    pub storage_starts: BTreeMap<rustc_middle::mir::Local, BTreeSet<rustc_middle::mir::Location>>,
    /// Whether a `Return` runs: the body can return to its caller.
    pub returns: bool,
    /// It has a caller: no `const` or `static`.
    pub is_fn: bool,
    /// The statements that build the value the caller gets.
    pub gives: BTreeSet<Location>,
    /// The blocks that run, with their runtime successors (`running_successors`).
    pub running: BTreeMap<rustc_middle::mir::BasicBlock, Vec<rustc_middle::mir::BasicBlock>>,
    /// The callees of the calls the desugaring makes (D13), by name.
    pub protocol_calls: BTreeSet<String>,
    /// Each temporary the program's expressions create, by MIR local: the
    /// expression as written, for a mark with no fact of its own.
    pub temp_sources: BTreeMap<rustc_middle::mir::Local, String>,
    /// Operations on statics, in MIR order.
    static_statements: Vec<StaticStatement>,
    /// agg2 (RESULT-WRAP): a returned call's place inside the returned
    /// value, by the call's location (`ArrowRecord::at`'s spelling), and
    /// whether its result owns a resource (`always_needs_drop`: an `Option`
    /// with a `None` doesn't).
    pub returned_paths: BTreeMap<Location, (Vec<crate::facts::value_flow::ReturnPart>, bool)>,
    /// D58.4: the transfers into an element of a returned `vec!`'s `Vec`
    /// and the returned constants, by index (`returned_parts`).
    pub vec_elements: BTreeSet<usize>,
    pub constant_returns: BTreeSet<usize>,
    pub static_references: BTreeSet<usize>,
    /// D58.4: the words naming the paths each temporary's normal drop
    /// drops something on, by the drop's location (`temp_drop_paths`).
    pub temp_drop_paths: BTreeMap<rustc_middle::mir::Location, Option<String>>,
}

impl SingleBody {
    /// txfix16: how long a caller's loan lasts, as the clauses about a
    /// borrow from the caller say it. A body no `Return` of which runs
    /// (`fn never(r: &String) -> ! { panic!(..) }`) never returns to its
    /// caller: "until the call returns" would say that it does.
    pub fn caller_borrow_lasts(&self) -> &'static str {
        if self.returns { "at least until the call returns" } else { "for the whole call, which never returns" }
    }

    /// The `sites` a runtime path from `from` (after it) reaches before any
    /// of `stops`.
    fn sites_after(&self, from: rustc_middle::mir::Location, sites: &BTreeSet<rustc_middle::mir::Location>,
        stops: &BTreeSet<rustc_middle::mir::Location>) -> BTreeSet<rustc_middle::mir::Location>
    {
        use rustc_middle::mir::Location;
        let mut found = BTreeSet::new();
        // (The first site or stop in `block` at or after `start`.)
        let scan = |block, start: usize, found: &mut BTreeSet<Location>| -> bool {
            let site = sites.range(Location { block, statement_index: start }..).next().filter(|s| s.block == block);
            let stop = stops.range(Location { block, statement_index: start }..).next().filter(|s| s.block == block);
            match (site, stop) {
                (Some(site), Some(stop)) if stop < site => false,
                (Some(site), _) => { found.insert(*site); false }
                (None, Some(_)) => false,
                (None, None) => true,
            }
        };
        if !scan(from.block, from.statement_index + 1, &mut found) { return found; }
        let (mut seen, mut queue) = (BTreeSet::new(), self.running.get(&from.block).cloned().unwrap_or_default());
        while let Some(b) = queue.pop() {
            if !seen.insert(b) { continue; }
            if scan(b, 0, &mut found) { queue.extend(self.running.get(&b).into_iter().flatten().copied()); }
        }
        found
    }
}

/// Each loan's kind by identity, including loans without a displayed Borrow fact.
pub(crate) fn loan_kinds(facts: &crate::facts::BodyFacts) -> BTreeMap<usize, LoanKind> {
    facts.loans.iter().map(|loan| (loan.loan, LoanKind::from(loan.kind))).collect()
}

/// Only a unique compiler local identifies a displayed column unambiguously.

/// A way out of a scope written on a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Exit { BreakLoop, BreakBlock, Continue, Return, Try }

impl Exit {

}

impl SingleBody {

}

impl SingleBody {

}

/// The exits written in a body (not its closures), by source line.
pub(crate) fn exit_rows(tcx: rustc_middle::ty::TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> BTreeMap<usize, Vec<Exit>> {
    struct V<'tcx> { tcx: rustc_middle::ty::TyCtxt<'tcx>, out: BTreeMap<usize, Vec<Exit>> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            use rustc_hir::ExprKind;
            let exit = match e.kind {
                // (not the `break` a `for` / `while` loop desugars to: no
                // `break` is written there. A `?` in a `try` block breaks
                // out of the block, and stays an exit.)
                ExprKind::Break(..) if matches!(e.span.desugaring_kind(),
                    Some(rustc_span::DesugaringKind::ForLoop | rustc_span::DesugaringKind::WhileLoop)) => None,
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
                // (An exit a macro writes is on the macro call's line.)
                let line = self.tcx.row_of(e.span.source_callsite()).0;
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

/// The adapter for annotation lookup: every boundary's HIR ancestry.
pub(crate) fn boundary_hirs(
    tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, model: &BodyModel,
) -> BTreeMap<(String, usize), Vec<rustc_hir::HirId>> {
    use rustc_utils::BodyExt;
    let mut out: BTreeMap<(String, usize), Vec<rustc_hir::HirId>> = BTreeMap::new();
    for place in model.places.values() {
        let name = &place.name;
        for b in &place.boundaries {
            let Some(at) = b.at else { continue };
            let ancestors = crate::facts::syntax_notes::effect_ancestors(tcx, body.location_to_hir_id(at));
            let entry = out.entry((name.clone(), b.row)).or_default();
            for hir in ancestors {
                if !entry.contains(&hir) { entry.push(hir); }
            }
        }
    }
    out
}

const CHAIN_FAILURE: &str = "a test in the chain fails";

/// The arm names of every branch of a body (`hover_messages`'s arm texts
/// take them: "If", "Else", "If let", a match arm's pattern).
pub(crate) fn arm_labels(
    tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts, compact: bool,
) -> BTreeMap<BranchId, Vec<String>> {
    use rustc_hir::{ExprKind, Node};
    // A let-chain is a series of pattern tests, not a Rust expression
    // that can sensibly be followed by "is false".
    fn let_chain(test: &rustc_hir::Expr<'_>) -> bool {
        match test.kind {
            ExprKind::Let(..) => true,
            ExprKind::Binary(op, a, b) if op.node == rustc_hir::BinOpKind::And =>
                let_chain(a) || let_chain(b),
            _ => false,
        }
    }
    let mut out = BTreeMap::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let key = crate::facts::draw_model::branch_key(branch);
        if out.contains_key(&key) { continue; }
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let labels = match expr.kind {
            ExprKind::If(cond, _, els) => {
                let first = if matches!(cond.kind, ExprKind::Let(..)) { crate::svg_generator::data::IF_LET_ARM } else { "If" };
                // (D71.3: an `if` with no `else` has no written else path:
                // it is where the condition is false, or for an `if let`
                // where the pattern doesn't match.)
                let second = if els.is_some() { "Else" }
                    else if matches!(cond.kind, ExprKind::Let(..)) { crate::svg_generator::data::NO_ELSE_LET_ARM }
                    else { crate::svg_generator::data::NO_ELSE_ARM };
                // The switch identifies the branch; its condition span only
                // supplies the words, never the path's identity.
                let mut test = cond;
                while let ExprKind::DropTemps(inner) = test.kind { test = inner; }
                let literal = matches!(test.kind, ExprKind::Lit(lit) if matches!(lit.node, rustc_ast::LitKind::Bool(_)));
                let second = if second == crate::svg_generator::data::NO_ELSE_ARM && literal {
                    format!("condition false: {}", crate::svg_generator::data::SKIPPED_BODY_CASE)
                } else if compact && second == crate::svg_generator::data::NO_ELSE_ARM
                    && let_chain(test) && matches!(test.kind, ExprKind::Binary(..)) {
                    format!("condition false: {CHAIN_FAILURE}")
                } else if second == crate::svg_generator::data::NO_ELSE_ARM && !cond.span.from_expansion() {
                    tcx.sess.source_map().span_to_snippet(cond.span).ok()
                        .map(|s| format!("condition false: `{}` is false", crate::utils::one_line(&s).replace('`', "&#96;")))
                        .unwrap_or_else(|| second.to_owned())
                } else { second.to_owned() };
                vec![first.to_owned(), second]
            }
            // CR18: an arm by its pattern and guard as written, on one line
            // (`Some(s) if s.len() > 3`); arms that still read alike (two
            // `Some(s)` arms told apart by an inner pattern a snippet can't
            // show, a macro's) by their place in the `match` too.
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => {
                let snippet = |span: rustc_span::Span| tcx.sess.source_map().span_to_snippet(span).map(|t| crate::utils::one_line(&t)).unwrap_or_default();
                let written: Vec<String> = arms.iter().map(|arm| match arm.guard {
                    Some(guard) => format!("{} if {}", snippet(arm.pat.span), snippet(guard.span)),
                    None => snippet(arm.pat.span),
                }).collect();
                written.iter().enumerate().map(|(i, label)| {
                    if written.iter().filter(|other| *other == label).count() > 1 { format!("{label} (arm {})", i + 1) } else { label.clone() }
                }).collect()
            }
            _ => continue,
        };
        out.insert(key, labels);
    }
    out
}

/// s4fix1 (Class 5a): map each MIR location inside a match arm's guard to its
/// `(BranchId, arm_index)`, and for each guarded arm find every other arm
/// index of the same `match` that can be entered from the match's pattern
/// switches without ever running that guard.
fn guard_arm_info<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    body: &rustc_middle::mir::Body<'tcx>,
    facts: &crate::facts::BodyFacts,
) -> (BTreeMap<Location, (BranchId, usize)>, BTreeMap<(BranchId, usize), BTreeSet<usize>>,
      BTreeMap<(BranchId, usize), (BTreeSet<rustc_middle::mir::BasicBlock>, Option<String>)>, BTreeSet<Location>) {
    use rustc_middle::mir::{BasicBlock, TerminatorKind};
    use rustc_utils::BodyExt;
    let in_guard_expr = |id: rustc_hir::HirId, span: rustc_span::Span| -> bool {
        if let rustc_hir::Node::Arm(a) = tcx.hir_node(id) {
            if a.guard.is_some_and(|g| g.span.contains(span)) {
                return true;
            }
        }
        let mut child = id;
        for (parent, node) in tcx.hir_parent_iter(id) {
            match node {
                rustc_hir::Node::Arm(a) => return a.guard.is_some_and(|g| g.hir_id == child),
                rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Closure(..)) => return false,
                _ => child = parent,
            }
        }
        false
    };
    let arm_body_of = |id: rustc_hir::HirId, target_branch: rustc_hir::HirId| -> Option<usize> {
        let mut child = id;
        let mut arm_hir = None;
        for (parent, node) in tcx.hir_parent_iter(id) {
            match node {
                rustc_hir::Node::Arm(a) if a.body.hir_id == child => arm_hir = Some(parent),
                rustc_hir::Node::Arm(_) => arm_hir = None,
                rustc_hir::Node::Expr(e) if parent == target_branch => {
                    if let rustc_hir::ExprKind::Match(_, arms, _) = e.kind {
                        return arm_hir.and_then(|ah| arms.iter().position(|a| a.hir_id == ah));
                    }
                    return None;
                }
                rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Closure(..)) => return None,
                _ => {}
            }
            child = parent;
        }
        None
    };
    let mut guard_arm: BTreeMap<Location, (BranchId, usize)> = BTreeMap::new();
    let mut guard_blocks: BTreeMap<(BranchId, usize), (rustc_hir::HirId, BTreeSet<BasicBlock>)> = BTreeMap::new();
    let mut any_guard_switch: BTreeSet<BasicBlock> = BTreeSet::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        for idx in 0..=data.statements.len() {
            let loc = Location { block: bb, statement_index: idx };
            let hir = body.location_to_hir_id(loc);
            let span = body.source_info(loc).span;
            if let Some(arm) = crate::facts::guarded_arm_attempt(tcx, hir, span) {
                let key = (crate::facts::draw_model::branch_key(arm.branch), arm.index);
                guard_arm.insert(loc, key.clone());
                if in_guard_expr(hir, span) {
                    guard_blocks.entry(key).or_insert_with(|| (arm.branch, BTreeSet::new())).1.insert(bb);
                    if idx == data.statements.len() {
                        any_guard_switch.insert(bb);
                    }
                }
            }
        }
    }
    let real_succs = |bb: BasicBlock| -> Vec<BasicBlock> {
        let term = body.basic_blocks[bb].terminator();
        let raw: Vec<BasicBlock> = match &term.kind {
            TerminatorKind::SwitchInt { discr, targets } => {
                let exhaustive = {
                    let discr_local = discr.place().and_then(|p| p.as_local());
                    let discr_ty = discr.ty(&body.local_decls, tcx);
                    let explicit = targets.iter().count();
                    if discr_ty.is_bool() && explicit >= 2 {
                        true
                    } else if let Some(dl) = discr_local {
                        body.basic_blocks[bb].statements.iter().rev().find_map(|st| {
                            let rustc_middle::mir::StatementKind::Assign(a) = &st.kind else { return None };
                            if a.0.local != dl { return None; }
                            let rustc_middle::mir::Rvalue::Discriminant(src) = a.1 else { return None };
                            let adt = src.ty(&body.local_decls, tcx).ty.ty_adt_def()?;
                            Some(adt.is_enum() && adt.variants().len() <= explicit)
                        }).unwrap_or(false)
                    } else {
                        false
                    }
                };
                if exhaustive {
                    targets.iter().map(|(_, t)| t).collect()
                } else {
                    crate::facts::graph::View::RuntimeNormal.successors(body, bb)
                }
            }
            _ => crate::facts::graph::View::RuntimeNormal.successors(body, bb),
        };
        raw.into_iter().filter(|&succ| {
            !body.basic_blocks[succ].is_cleanup
                && !matches!(body.basic_blocks[succ].terminator().kind, TerminatorKind::Unreachable)
        }).collect()
    };
    let mut bypassed_arms: BTreeMap<(BranchId, usize), BTreeSet<usize>> = BTreeMap::new();
    for ((branch_key, arm_idx), (branch_hir, gblocks)) in &guard_blocks {
        let mut past: BTreeSet<BasicBlock> = BTreeSet::new();
        let mut queue = vec![rustc_middle::mir::START_BLOCK];
        while let Some(bb) = queue.pop() {
            if !gblocks.contains(&bb) && past.insert(bb) { queue.extend(real_succs(bb)); }
        }
        let switch_blocks: BTreeSet<BasicBlock> = facts.switches.iter()
            .filter(|s| s.branch == Some(*branch_hir))
            .map(|s| s.edge.switch.block)
            .filter(|bb| !gblocks.contains(bb) && !any_guard_switch.contains(bb))
            // (A test that only a failed guard leads to is no way past it.)
            .filter(|bb| past.contains(bb))
            .collect();
        if switch_blocks.is_empty() { continue; }
        // Blocks reachable from this match's pattern switches without entering `gblocks`.
        let mut avoid_guard: BTreeSet<BasicBlock> = BTreeSet::new();
        let mut queue: Vec<BasicBlock> = switch_blocks.iter().copied().collect();
        while let Some(bb) = queue.pop() {
            if !avoid_guard.insert(bb) { continue; }
            for succ in real_succs(bb) {
                if !gblocks.contains(&succ) && !avoid_guard.contains(&succ) {
                    queue.push(succ);
                }
            }
        }
        let mut others: BTreeSet<usize> = BTreeSet::new();
        for s in &facts.switches {
            if s.branch == Some(*branch_hir) && avoid_guard.contains(&s.edge.switch.block)
                && avoid_guard.contains(&s.edge.successor)
                && real_succs(s.edge.switch.block).contains(&s.edge.successor)
            {
                if let Some(other) = s.arm.filter(|&a| a != *arm_idx) {
                    others.insert(other);
                }
            }
        }
        // (`_ => ()` has neither a test nor code of its own. A mismatch
        // that gets past every other arm's entry is on its path.)
        if let rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, arms, _), span, .. }) = tcx.hir_node(*branch_hir) {
            let entry = |a: usize| facts.switches.iter().any(|s| s.branch == Some(*branch_hir) && s.arm == Some(a));
            let last = arms.len() - 1;
            if last != *arm_idx && !entry(last) {
                let entries: BTreeSet<BasicBlock> = facts.switches.iter()
                    .filter(|s| s.branch == Some(*branch_hir) && s.arm.is_some())
                    .map(|s| s.edge.successor).collect();
                let mut seen: BTreeSet<BasicBlock> = BTreeSet::new();
                let mut queue: Vec<BasicBlock> = switch_blocks.iter().copied()
                    .filter(|bb| !entries.contains(bb)).collect();
                while let Some(bb) = queue.pop() {
                    if gblocks.contains(&bb) || entries.contains(&bb) || !seen.insert(bb) { continue; }
                    let data = &body.basic_blocks[bb];
                    let outside = (0..=data.statements.len()).any(|idx| {
                        let at = body.source_info(Location { block: bb, statement_index: idx }).span.source_callsite();
                        !at.is_dummy() && !span.contains(at)
                    });
                    if outside { others.insert(last); break; }
                    queue.extend(real_succs(bb));
                }
            }
        }
        for &bb in &avoid_guard {
            let data = &body.basic_blocks[bb];
            for idx in 0..=data.statements.len() {
                let loc = Location { block: bb, statement_index: idx };
                if let Some(other) = arm_body_of(body.location_to_hir_id(loc), *branch_hir) {
                    if other != *arm_idx {
                        others.insert(other);
                    }
                }
            }
        }
        if !others.is_empty() {
            bypassed_arms.insert((branch_key.clone(), *arm_idx), others);
        }
    }
    // txfix2: the blocks of a guard's code, or the first block past it,
    // that run only once the guard turned out false: no path inside the
    // `match` from them reaches a block of the arm's body.
    let mut false_blocks: BTreeMap<(BranchId, usize), (BTreeSet<BasicBlock>, Option<String>)> = BTreeMap::new();
    for (key, (branch_hir, gblocks)) in &guard_blocks {
        // (By source span: a MIR location's lint-root HIR is coarser than
        // the arm's body, `=> 1`.)
        let rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, arms, _), span: match_span, .. }) = tcx.hir_node(*branch_hir) else { continue };
        let Some(arm) = arms.get(key.1) else { continue };
        // (The arm's body's own code: an assignment or a call, not the
        // scope bookkeeping, `StorageDead`s, the guard's false edge carries
        // with the body's span too.)
        // (`=> format!(..)`: the arm's body is the macro's call as written.)
        let body_span = arm.body.span.source_callsite();
        let in_body = |span: rustc_span::Span| { let span = span.source_callsite(); !span.is_dummy() && body_span.contains(span) };
        let own: BTreeSet<BasicBlock> = body.basic_blocks.iter_enumerated()
            .filter(|(_, data)| !data.is_cleanup)
            .filter(|(_, data)| data.statements.iter().any(|st| matches!(st.kind, rustc_middle::mir::StatementKind::Assign(_)) && in_body(st.source_info.span))
                || !matches!(data.terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. } | TerminatorKind::FalseUnwind { .. })
                    && in_body(data.terminator().source_info.span))
            .map(|(bb, _)| bb).collect();
        if own.is_empty() { continue; }
        // (A block of the `match` itself: every statement of it written
        // inside the `match`. The walk stops where control leaves it, so a
        // loop around the `match` doesn't bring the false side back to the
        // arm.)
        let in_match = |bb: BasicBlock| {
            let data = &body.basic_blocks[bb];
            (0..=data.statements.len()).all(|idx| {
                let span = body.source_info(Location { block: bb, statement_index: idx }).span.source_callsite();
                span.is_dummy() || match_span.contains(span)
            })
        };
        let reaches_arm = |start: BasicBlock| -> bool {
            let mut seen: BTreeSet<BasicBlock> = BTreeSet::new();
            let mut stack = vec![start];
            while let Some(bb) = stack.pop() {
                if own.contains(&bb) { return true; }
                if !seen.insert(bb) || !in_match(bb) { continue; }
                stack.extend(real_succs(bb));
            }
            false
        };
        let candidates: BTreeSet<BasicBlock> = gblocks.iter().copied().chain(gblocks.iter().flat_map(|&bb| real_succs(bb))).collect();
        let falses: BTreeSet<BasicBlock> = candidates.into_iter().filter(|&bb| !reaches_arm(bb)).collect();
        // (The guard's source as a code span, at most 30 characters.)
        let words = arm.guard.filter(|g| !g.span.from_expansion())
            .and_then(|g| tcx.sess.source_map().span_to_snippet(g.span).ok())
            .map(|t| crate::utils::one_line(&t)).filter(|t| t.len() <= 30 && !t.contains('`'))
            .map(|t| format!("`{t}`"));
        if !falses.is_empty() {
            false_blocks.insert(key.clone(), (falses, words));
        }
    }
    // A guard in an or-pattern can compile to several copies of one
    // call. The wildcard does not bypass a call if every normal route
    // from entry reaches one such copy. Least fixed point: successors
    // in cycles without a proven cut give no positive evidence.
    let mut forced = BTreeSet::new();
    let mut calls = BTreeMap::<_, BTreeSet<Location>>::new();
    for (&loc, arm) in &guard_arm {
        let block = &body.basic_blocks[loc.block];
        if loc.statement_index != block.statements.len()
            || !matches!(block.terminator().kind, TerminatorKind::Call { .. })
        {
            continue;
        }
        let span = body.source_info(loc).span;
        if !span.is_dummy() && !span.from_expansion() {
            calls.entry((*arm, span.lo(), span.hi())).or_default().insert(loc);
        }
    }
    for sites in calls.values().filter(|s| s.len() > 1) {
        let mut covers: BTreeSet<_> = sites.iter().map(|s| s.block).collect();
        loop {
            let prior = covers.len();
            for bb in body.basic_blocks.indices().rev() {
                if covers.contains(&bb) || body.basic_blocks[bb].is_cleanup {
                    continue;
                }
                let next = real_succs(bb);
                if !next.is_empty() && next.iter().all(|b| covers.contains(b)) {
                    covers.insert(bb);
                }
            }
            if covers.len() == prior { break; }
        }
        if covers.contains(&rustc_middle::mir::START_BLOCK) {
            forced.extend(sites.iter().copied());
        }
    }
    (guard_arm, bypassed_arms, false_blocks, forced)
}

/// tr3 (D22): each `?`'s success binding (`SingleBody::try_payloads`):
/// the MIR locals the `?`'s desugaring declares inside its own `match`
/// (`Continue(val) => val`), with the operand the student wrote and the
/// payload's name in the operand's type: the Ok value of a `Result`, the
/// Some value of an `Option`, else the value `?` takes out.
fn try_payloads<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, facts: &crate::facts::BodyFacts)
    -> BTreeMap<rustc_middle::mir::Local, (String, &'static str, Option<String>, Option<Location>, bool)> {
    use rustc_hir::{ExprKind, LangItem, MatchSource, Node, PatKind};
    use rustc_utils::BodyExt;
    let mut out = BTreeMap::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let ExprKind::Match(scrutinee, arms, MatchSource::TryDesugar(_)) = expr.kind else { continue };
        // (`Try::branch(operand)`: the operand as written.)
        let ExprKind::Call(_, [operand]) = scrutinee.kind else { continue };
        let Ok(written) = tcx.sess.source_map().span_to_snippet(operand.span) else { continue };
        // (The call the operand is: a method by its name, a function by its
        // path as written, without a turbofish, D36.)
        let call = match operand.kind {
            ExprKind::MethodCall(segment, ..) if !operand.span.from_expansion() => Some(segment.ident.to_string()),
            ExprKind::Call(callee, _) if !operand.span.from_expansion() => tcx.sess.source_map().span_to_snippet(callee.span).ok()
                .map(|path| path.split("::<").next().unwrap_or_default().to_owned()),
            _ => None,
        };
        let typeck = tcx.typeck(expr.hir_id.owner);
        let callee_is_closure = match operand.kind {
            ExprKind::Call(callee, _) if !operand.span.from_expansion() =>
                typeck.expr_ty(callee).peel_refs().is_closure() && matches!(callee.kind, ExprKind::Path(_)),
            _ => false,
        };
        let call_at = call.as_ref().and_then(|_| {
            let is_non_deref = |bb: rustc_middle::mir::BasicBlock, data: &rustc_middle::mir::BasicBlockData<'tcx>| {
                match &data.terminator().kind {
                    rustc_middle::mir::TerminatorKind::Call { func, .. }
                        if crate::facts::draw_model::call_protocol(tcx, func) != Some("deref") => Some(body.terminator_loc(bb)),
                    _ => None,
                }
            };
            body.basic_blocks.iter_enumerated().find_map(|(bb, data)| {
                is_non_deref(bb, data).filter(|&at| body.location_to_hir_id(at) == operand.hir_id)
            }).or_else(|| body.basic_blocks.iter_enumerated().find_map(|(bb, data)| {
                is_non_deref(bb, data).filter(|_| operand.span.contains(data.terminator().source_info.span))
            }))
        });
        let payload = match typeck.expr_ty(operand).ty_adt_def().map(|adt| tcx.def_path_str(adt.did())) {
            Some(path) if path == "std::result::Result" || path == "core::result::Result" => "Ok value",
            Some(path) if path == "std::option::Option" || path == "core::option::Option" => "Some value",
            _ => "value",
        };
        // (The `Continue` arm's binding, by its debug info: the MIR local
        // the pattern binds.)
        for arm in arms {
            let (path, inner) = match arm.pat.kind {
                PatKind::Struct(ref path, [field], _) => (path, field.pat),
                PatKind::TupleStruct(ref path, [inner], _) => (path, inner),
                _ => continue,
            };
            let rustc_hir::def::Res::Def(_, variant) = typeck.qpath_res(path, arm.pat.hir_id) else { continue };
            if !tcx.is_lang_item(variant, LangItem::ControlFlowContinue) { continue; }
            let PatKind::Binding(..) = inner.kind else { continue };
            for info in &body.var_debug_info {
                if let rustc_middle::mir::VarDebugInfoContents::Place(place) = info.value {
                    if place.projection.is_empty() && info.source_info.span == inner.span {
                        out.insert(place.local, (written.clone(), payload, call.clone(), call_at, callee_is_closure));
                    }
                }
            }
        }
    }
    out
}

/// bkfix 1: a macro's own call's hand-off that MIR names by the enclosing
/// value (`p` for `p.y` in `println!("{} {}", p.x(), p.y)`), where the place
/// it refers to is a drawn column with its own hand-off to the same call on
/// the row: that column's, drawn there, never as the enclosing value passed.
fn drawn_by_alias(body: &SingleBody, r: &crate::facts::draw_model::ArrowRecord, drawn: &dyn Fn(&PlaceId) -> bool) -> bool {
    let Arrow::Borrow { holder, kind, row, .. } = &r.arrow else { return false };
    r.macro_alias.as_ref().is_some_and(|c| drawn(c) && body.model.arrow_records.iter().any(|other|
        other.from_places.contains(c) && matches!(&other.arrow, Arrow::Borrow { holder: h, kind: k, row: rr, .. }
            if h == holder && k == kind && rr == row)))
}

/// The row a construction's store is drawn on: its place's `Init` there.
fn c_row(body: &SingleBody, c: &crate::facts::draw_model::transfers::Construction) -> usize {
    body.model.place_at(&c.place).and_then(|p| p.boundaries.iter().find(|b| b.at == Some(c.at) && b.effects.contains(&Fx::Init)))
        .map_or(usize::MAX, |b| b.row)
}

/// D42: the whole copies and moves that carry the field column `field`
/// along (`let q = p;` carries `p.0` to `q.0`): (parent, the destination's
/// same field, row, whether a copy), where both fields are drawn columns.
fn whole_part_transfers(body: &SingleBody, cols: &BodyColumns<'_>, field: &PlaceId)
    -> Vec<(PlaceId, PlaceId, usize, bool)> {
    let drawn = |p: &PlaceId| cols.column_for_place(body.function.body, p).is_some();
    // (Only a whole transfer that holds on every path through its row: one
    // an or-pattern's alternative makes, "When t.0 is false: Move from t.1
    // to y", carries its fields only then, and its own arrow says when.)
    // A carried field requires a strict projection. Check the expensive
    // path condition only for transfers that could carry this place.
    if field.projection.is_empty() { return Vec::new(); }
    body.model.arrows.iter().filter_map(|a| match a {
        Arrow::Copy { from, to, row } => Some((a, from, to, *row, true)),
        Arrow::Move { from, to, row } => Some((a, from, to, *row, false)),
        _ => None,
    }).filter_map(|(arrow, from, to, row, copy)| {
        let from_p = body.model.endpoint_column(from)?;
        let to_p = body.model.endpoint_column(to)?;
        if !drawn(from_p) || !drawn(to_p) || from_p == to_p { return None; }
        if field.local != from_p.local || field.projection.len() <= from_p.projection.len() { return None; }
        let suffix = field.projection.strip_prefix(from_p.projection.as_slice())?;
        if !matches!(suffix.first(), Some(crate::facts::schema::EndProjection::Field(_))) { return None; }
        let mut dest = to_p.clone();
        dest.projection.extend_from_slice(suffix);
        (drawn(&dest) && body.model.records_of(arrow).all(|r| r.condition.is_none() && r.alternative.is_none()))
            .then(|| (from_p.clone(), dest, row, copy))
    }).collect()
}

/// D22: whether the transfer `r` goes into the call a `for` loop makes,
/// or into what that call takes (`TempPlaceModel::for_loop_inputs`).
fn into_loop(body: &SingleBody, r: &crate::facts::draw_model::ArrowRecord) -> bool {
    let at: Vec<Location> = call_occurrence(r).into_iter().chain(r.at.clone()).collect();
    body.model.temporaries.values().any(|t| t.for_loop_call.into_iter().chain(t.for_loop_inputs.iter().copied())
        .any(|c| at.contains(&c)))
}

/// The call occurrence a transfer into a call reaches, by its MIR location:
/// the call's (`consumer`), the call whose operand its statement stages
/// (`_3 = move (_1.0)` before `drop(move _3)`), or its own call's.
fn call_occurrence(r: &crate::facts::draw_model::ArrowRecord) -> Option<Location> {
    r.consumer.clone().or_else(|| r.operand_of.first().map(|(o, _)| o.at))
        .or_else(|| r.call.as_ref().and(r.at.clone()))
}

/// D41: unwind notes ("if this operation unwinds, x is dropped here") are
/// off unless `RV_UNWIND_NOTES=1`, and then only in tooltips.
pub(crate) fn unwind_notes() -> bool {
    std::env::var_os("RV_UNWIND_NOTES").is_some_and(|v| v == "1")
}

/// lfE (D41.1): whether an end occurs on a macro's own panicking leg
/// (`assert_eq!`'s failure path) is tracked structurally on `LineMeta.panic_leg`
/// instead of wrapping text in control characters.

/// F8 (cn2, D46.3): one drop in a closure body that has no panel: stated
/// on the closure expression's row in the enclosing body, "If the closure
/// runs, …", by its census identity.
#[derive(Clone, Debug)]
pub(crate) struct ClosureDrop {
    pub effect: crate::facts::effects::EffectId,
}

/// vfix1 (NC2): a closure body's drop, said with the condition it runs on,
/// as a `fn`'s drops are:
/// - a drop only an early exit runs: "If the `?` at L6 returns early, out
///   is dropped before the closure returns; otherwise out is moved into the
///   closure's return value at L9" (the otherwise where the place's only
///   move is that one and this is its only exit drop);
/// - a scope-end drop that not every run of the closure reaches (MIR: its
///   block doesn't dominate every `return`; an arm's local, a loop's, a
///   place an early exit moved): "If the closure reaches the end of s's
///   scope at L6, s is dropped there";
/// - a drop a drop flag decides: "…, unless its value was moved out first
///   (at L5, into the closure's return value)".
///
/// By the drop's own facts (`early_exit`, `how`, its MIR location), the
/// place's other exit drops and the closure's `Move` facts of the place.
#[allow(clippy::too_many_arguments)]
fn closure_drop_text(label: &str, path: Option<&str>, how: DropHow, early_exit: Option<usize>, row: usize, every_run: bool,
    exits: &BTreeMap<usize, Vec<Exit>>, moves: &[(String, usize, bool)], sole_exit_drop: bool) -> String {
    let moves_of: Vec<&(String, usize, bool)> = path.map(|p| moves.iter().filter(|(m, ..)| m == p).collect()).unwrap_or_default();
    let Some(exit_row) = early_exit else {
        let row = crate::row_space::shown_line(row);
        let text = match (every_run, path) {
            (true, _) => format!("If the closure runs, {label} is dropped before the closure returns"),
            (false, Some(_)) => format!("If the closure reaches the end of {label}'s scope at L{row}, {label} is dropped there"),
            (false, None) => format!("If the closure reaches L{row}, {label} is dropped there"),
        };
        if how != DropHow::DropsIfInit { return text; }
        let mut rows: Vec<String> = moves_of.iter().map(|(_, row, to_return)|
            { let row = crate::row_space::shown_line(row); if *to_return { format!("at L{row}, into the closure's return value") } else { format!("at L{row}") } }).collect();
        rows.dedup();
        return match rows.as_slice() {
            [] => format!("{text}, unless its value was moved out first"),
            _ => format!("{text}, unless its value was moved out first ({})", rows.join("; ")),
        };
    };
    let row = exit_row;
    let shown = crate::row_space::shown_line(row);
    let (cond, there) = match exits.get(&row).map(Vec::as_slice) {
        Some([Exit::Try]) => (format!("the `?` at L{shown} returns early"), false),
        Some([Exit::Return]) => (format!("the closure returns through the `return` at L{shown}"), false),
        Some([Exit::BreakLoop]) => (format!("the loop ends through the `break` at L{shown}"), true),
        Some([Exit::BreakBlock]) => (format!("the block ends through the `break` at L{shown}"), true),
        Some([Exit::Continue]) => (format!("the loop goes on through the `continue` at L{shown}"), true),
        _ => (format!("the closure leaves early at L{shown}"), true),
    };
    let text = if there { format!("If {cond}, {label} is dropped there") } else { format!("If {cond}, {label} is dropped before the closure returns") };
    match moves_of.as_slice() {
        [(_, m, true)] if sole_exit_drop && !there => format!("{text}; otherwise {label} is moved into the closure's return value at L{}", crate::row_space::shown_line(m)),
        _ => text,
    }
}

/// bkfix3 (c9_08): for each parameter of closure `closure` that a call in
/// `parent` hands it a payload of its receiver
/// (`semantics::closure_param_payload`): the callee's name, the variant,
/// and the receiver as written (`r` in `r.unwrap_or_else(|e| ..)`), by the
/// parameter's MIR local in the closure's body.
fn closure_param_sources(tcx: rustc_middle::ty::TyCtxt<'_>, parent: rustc_span::def_id::LocalDefId, closure: rustc_hir::def_id::DefId)
    -> BTreeMap<rustc_middle::mir::Local, (String, String, String)> {
    use rustc_middle::mir::TerminatorKind;
    use rustc_utils::BodyExt;
    let mut out = BTreeMap::new();
    let Some(local) = closure.as_local() else { return out };
    let closure_body = &crate::portable::get_body_with_borrowck_facts(tcx, local).body;
    let body = &crate::portable::get_body_with_borrowck_facts(tcx, parent).body;
    for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) {
        let TerminatorKind::Call { func, args, fn_span, .. } = &data.terminator().kind else { continue };
        let Some(k) = args.iter().position(|a| matches!(a.node.ty(body, tcx).kind(), rustc_middle::ty::TyKind::Closure(d, _) if *d == closure)) else { continue };
        let Some((callee, _)) = func.const_fn_def() else { continue };
        let Some(name) = crate::facts::draw_model::callee_name(tcx, func, *fn_span) else { continue };
        // (The receiver as written: a method call's receiver, or a path
        // call's first argument.)
        let at = body.terminator_loc(bb);
        let receiver = match tcx.hir_node(body.location_to_hir_id(at)) {
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::MethodCall(_, recv, ..), .. }) => Some(recv.span),
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Call(_, [first, ..]), .. }) => Some(first.span),
            _ => None,
        };
        let Some(receiver) = receiver.filter(|s| !s.from_expansion()).and_then(|s| tcx.sess.source_map().span_to_snippet(s).ok()) else { continue };
        // (A closure's own MIR: `_1` is its environment, its parameters follow.)
        for param in 0..closure_body.arg_count.saturating_sub(1) {
            if let Some(variant) = crate::facts::semantics::closure_param_payload(tcx, callee, k, param) {
                out.insert(rustc_middle::mir::Local::from_usize(param + 2), (name.clone(), variant, receiver.trim().to_owned()));
            }
        }
    }
    out
}

/// clos1 (bkfix3, c9_08): for a closure drawn inline, what its parameters
/// receive where the signature of the function it is passed to says so
/// (`closure_param_sources`), on each parameter's own column, on the row
/// the closure is written on.
pub(crate) fn closure_param_marks(tcx: rustc_middle::ty::TyCtxt<'_>, closure: rustc_span::def_id::LocalDefId, facts: &crate::facts::BodyFacts) -> Vec<closure_inline::CaptureMark> {
    let Some(parent) = tcx.opt_parent(closure.to_def_id()).and_then(|p| p.as_local()) else { return Vec::new() };
    let row = tcx.sess.source_map().row_of(tcx.def_span(closure)).0;
    closure_param_sources(tcx, parent, closure.to_def_id()).into_iter().filter_map(|(local, (callee, variant, receiver))| {
        let name = facts.bindings.locals.get(&local)?.clone();
        // (A Copy payload is copied in: nothing to own.)
        // (clfix1 class 5: nor a reference, `Option<&mut i32>`'s payload:
        // a reference never owns.)
        let copy = facts.vars.iter().any(|v| v.local == local.as_usize() && v.capture.is_none() && (v.copy || v.kind != crate::facts::schema::VarKind::Owner));
        let verb = if copy { "receives" } else { "takes ownership of" };
        let text = format!("When {} calls the closure, its parameter {} {verb} the {} payload of {}",
            styled_name_html(&callee), styled_name_html(&name), styled_name_html(&variant), styled_name_html(&receiver));
        Some(closure_inline::CaptureMark { source: name, row, event: "closure_param", text, closure: None, occurrences: Vec::new(), tokens: Vec::new(), local: true })
    }).collect()
}

/// F8: the closures written directly in `def_id`'s body (by their MIR
/// facts' def parent), and each normal-route drop that drops something in
/// them. Unwind-only drops stay with `RV_UNWIND_NOTES` (D41).
pub(crate) fn closure_drops(tcx: rustc_middle::ty::TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId, bodies: &[crate::facts::BodyFacts]) -> Vec<ClosureDrop> {
    use crate::facts::effects::{EffectId, EffectKind, EffectSlot};
    let mut out = Vec::new();
    // (A closure the student wrote: not an `async` block's coroutine.)
    // (clos1: of one drawn inline, whose drops its own columns draw, only a
    // temporary's drop on a row where neither its own drawing nor a capture
    // mark has a mark, `closure_inline::capture_marks`.)
    let capture_rows: BTreeSet<(u32, usize)> = closure_inline::capture_marks(tcx, def_id, bodies, &crate::expr_visitor_utils::BindingNameCache::default(), None)
        .iter().filter(|m| !m.local).filter_map(|m| Some((m.closure?.index.as_u32(), m.row))).collect();
    for b in bodies.iter().filter(|b| b.kind == BodyKind::Closure && tcx.coroutine_kind(b.def_id).is_none() && tcx.opt_parent(b.def_id) == Some(def_id.to_def_id())) {
        let inline = b.def_id.as_local().is_some_and(|l| crate::facts::draws_inline(tcx, l));
        let homed: BTreeSet<usize> = if inline { closure_inline::local_rows(b) } else { BTreeSet::new() };
        let exits = b.def_id.as_local().map(|local| exit_rows(tcx, local)).unwrap_or_default();
        // (vfix1: the closure's moves out of its places, by row, and whether
        // into its return value.)
        let moves: Vec<(String, usize, bool)> = b.rows.iter().flat_map(|r| r.facts.iter().map(move |ev| (r.line, ev)))
            .filter_map(|(line, ev)| match &ev.fact {
                crate::facts::Fact::Move { path, to, .. } => Some((path.clone(), line, to == "<return>")),
                _ => None,
            }).collect();
        let normal = |ev: &&crate::facts::schema::Ev| ev.drop_route != crate::facts::schema::DropRoute::Unwind;
        let exit_drops = |p: &str| b.rows.iter().flat_map(|r| &r.facts).filter(normal)
            .filter(|ev| matches!(&ev.fact, crate::facts::Fact::Drop { path, how, early_exit: Some(_), .. } if path == p && *how != DropHow::NothingToDrop)).count();
        // (Whether every run of the closure that returns passes a
        // location: its block dominates each `return` of the closure's MIR.)
        let mir = b.def_id.as_local().map(|local| &crate::portable::get_body_with_borrowck_facts(tcx, local).body);
        // (bkfix3, c9_08: a parameter's value, where the signature of the
        // function the closure is passed to says where it comes from.)
        let param_sources = closure_param_sources(tcx, def_id, b.def_id);
        let every_run = |at: rustc_middle::mir::Location| mir.is_some_and(|mir| {
            let dominators = mir.basic_blocks.dominators();
            mir.basic_blocks.iter_enumerated().filter(|(_, data)| matches!(data.terminator().kind, rustc_middle::mir::TerminatorKind::Return))
                .all(|(block, _)| dominators.dominates(at.block, block))
        });
        for (line, ev) in b.rows.iter().flat_map(|r| r.facts.iter().map(move |ev| (r.line, ev))) {
            if ev.drop_route == crate::facts::schema::DropRoute::Unwind { continue; }
            if inline && (!matches!(ev.fact, crate::facts::Fact::TempDrop { .. }) || homed.contains(&line) || capture_rows.contains(&(b.def_id.index.as_u32(), line))) { continue; }
            let (_, role) = match &ev.fact {
                crate::facts::Fact::Drop { path, how, early_exit, .. } if *how != DropHow::NothingToDrop => {
                    let label = styled_name_html(&crate::expr_visitor_utils::display_text(path));
                    let text = closure_drop_text(&label, Some(path), *how, *early_exit, line,
                        every_run(ev.occurrence.at), &exits, &moves, exit_drops(path) == 1);
                    let source = ev.place.as_ref().filter(|p| p.projection.is_empty()).and_then(|p| param_sources.get(&p.local));
                    let text = match source {
                        Some((callee, variant, receiver)) => format!("When {} calls the closure, its parameter {label} takes ownership of the {} payload of {}. {text}",
                            styled_name_html(callee), styled_name_html(variant), styled_name_html(receiver)),
                        None => text,
                    };
                    (text, EffectKind::Drop)
                }
                crate::facts::Fact::TempDrop { what, remainder, early_exit, .. } if remainder.value != crate::facts::schema::TempValue::Empty =>
                    (closure_drop_text(&format!("the temporary created by {}",
                        crate::svg_generator::hover_messages::escape_tooltip_name(&crate::facts::draw_model::temporary_source_words(what))), None, DropHow::Drops, *early_exit, line,
                        every_run(ev.occurrence.at), &exits, &moves, false), EffectKind::TempDrop),
                _ => continue,
            };
            let slot = match &ev.fact {
                crate::facts::Fact::TempDrop { place, .. } => Some(place.clone()),
                _ => ev.place.clone(),
            };
            let effect = EffectId { body: crate::facts::effects::BodyId::new(b.def_id, tcx.def_path_str(b.def_id)), occurrence: ev.occurrence,
                slot: slot.map_or(EffectSlot::Structural("unresolved drop place"), EffectSlot::Place), role };
            if out.iter().any(|d: &ClosureDrop| d.effect == effect) { continue; }
            out.push(ClosureDrop {   effect });
        }
    }
    out
}

/// A body's model and the renderer's inputs beside it, built once the walk
/// has registered the body's columns (`shared`: the columns that draw
/// several MIR locals, which the model binds exactly).
#[allow(clippy::too_many_arguments)]
pub(crate) fn single_body<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    body: &rustc_middle::mir::Body<'tcx>,
    bwf: &rustc_borrowck::consumers::BodyWithBorrowckFacts<'tcx>,
    facts: &crate::facts::BodyFacts,
    table: &StateTable,
    def_id: rustc_span::def_id::LocalDefId,
    fn_line: usize,
    shared: &[(String, Vec<PlaceId>)],
    bindings: &crate::expr_visitor_utils::BindingNameCache,
) -> SingleBody {
    let function = FunctionStart { body: def_id.to_def_id(), line: fn_line };
    let model = BodyModel::build(tcx, body, bwf, facts, table, function, shared, bindings);
    let running = crate::facts::draw_model::running_successors(tcx, body);
    let (guard_arm, _, _, _) = guard_arm_info(tcx, body, facts);
    let later_tests = facts.switches.iter().filter_map(|s| {
        let (branch, arm) = (s.branch?, s.arm?);
        // (A `while`'s condition belongs to its loop.)
        let is_if = matches!(tcx.hir_node(branch), rustc_hir::Node::Expr(e) if matches!(e.kind,
            rustc_hir::ExprKind::If(..) | rustc_hir::ExprKind::Loop(_, _, rustc_hir::LoopSource::While, _)));
        let is_guard = guard_arm.get(&s.edge.switch).is_some_and(|k| *k != (crate::facts::draw_model::branch_key(branch), arm));
        let first = !facts.switches.iter().any(|o| o.branch == Some(branch) && o.edge.switch != s.edge.switch
            && body.basic_blocks.dominators().dominates(o.edge.switch.block, s.edge.switch.block));
        ((is_if || is_guard) && !first).then_some((crate::facts::draw_model::branch_key(branch), arm, s.edge.switch))
    }).collect::<Vec<_>>();
    let mut last_test_rows: BTreeMap<(BranchId, usize), (usize, Location)> = BTreeMap::new();
    for s in &facts.switches {
        let (Some(branch), Some(arm)) = (s.branch, s.arm) else { continue };
        let (key, at) = (crate::facts::draw_model::branch_key(branch), s.edge.switch);
        let row = tcx.end_row_of(body.source_info(at).span.source_callsite()).0;
        if row <= tcx.row_of(tcx.hir_span(branch)).0 || !later_tests.contains(&(key, arm, at)) || guard_arm.contains_key(&at) { continue; }
        let last = last_test_rows.entry((key, arm)).or_insert((row, at));
        *last = (*last).max((row, at));
    }
    let required = facts.required_arms(body);
    let flow = std::rc::Rc::new(crate::facts::claims::fam2::freeze(tcx, body));
    let mut metadata_copies = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        use rustc_middle::mir::{Operand, Rvalue, StatementKind, UnOp};
        for (statement_index, stmt) in data.statements.iter().enumerate() {
            let StatementKind::Assign(assignment) = &stmt.kind else {
                continue;
            };
            let Rvalue::UnaryOp(UnOp::PtrMetadata, Operand::Copy(p)) = &assignment.1 else {
                continue;
            };
            if p.projection.is_empty() {
                metadata_copies.insert(
                    Location {
                        block,
                        statement_index,
                    },
                    (p.local, matches!(body.local_decls[p.local].ty.kind(),
                        rustc_middle::ty::Ref(_, t, _) if t.is_slice())),
                );
            }
        }
    }
    let mut out = SingleBody {
        graph: Default::default(),
        selection: crate::facts::selection::Selection::collect(tcx, body),
        
        named_shared_returns: crate::facts::semantics::named_shared_returns(tcx,body),
        
        
        flow,
        drops: scope::DropFacts::new(tcx, body, facts, &model),
        fn_line,
        closing_line: tcx.end_row_of(tcx.hir_body_owned_by(def_id).value.span).0,
        function,
        arm_labels: arm_labels(tcx, facts, true),
        macro_branches: facts.switches.iter().filter_map(|s| s.branch)
            .filter(|branch| matches!(tcx.hir_node(*branch), rustc_hir::Node::Expr(e) if e.span.from_expansion()))
            .map(|branch| crate::facts::draw_model::branch_key(branch)).collect(),
        required_arms: required.iter()
            .map(|(&bb, path)| (bb, crate::facts::draw_model::leg_label(path))).collect(),
        // (intR12, D58.3: also a part of any other `&&`/`||`: `let _ = stop
        // && { s = … }` assigns s only if `stop` is true, in an arm's body
        // as anywhere. vfix5: every effect of the right side, whatever the
        // chain's value goes to, `let ok = c && consume(s)` or a function's
        // `c && consume(s)`: s moves only if `c` is true. A place the chain's
        // value goes to is written on both paths, so its dot says the
        // condition only where all its effects are in the part, CR23's
        // dot rule below.)
        condition_parts: body.basic_blocks.iter_enumerated().flat_map(|(block, data)|
            (0..=data.statements.len()).map(move |statement_index| rustc_middle::mir::Location { block, statement_index }))
            .filter_map(|at| {
                use crate::facts::draw_model::release_ends as re;
                let path = re::chain_path(tcx, body, at)?;
                (!re::in_let_chain(tcx, body, at, &path) && !re::in_any_let_chain(tcx, body, at, &path)).then_some(())?;
                Some((at, path.words?))
            }).collect(),
        try_payloads: try_payloads(tcx, body, facts),
        loan_kinds: loan_kinds(facts),
        
        component_dests: crate::facts::component_dests(tcx, body, facts),
        closure_drops: Vec::new(),
        capture_marks: Vec::new(),
        closure_frame: None,
        never_created: false,
        
        let_else_stores: facts.let_else_stores.clone(),
        
        
        loop_notes: crate::facts::notes::loop_notes(tcx, body, facts, def_id),
        
        
        boundary_hirs: BTreeMap::new(),
        static_sources: BTreeMap::new(),
        static_reference_stores: BTreeMap::new(),
        wild_params: Vec::new(),
        static_statements: static_statements(tcx, body),
        
        
        returned_paths: facts.value_flow.returned_paths().into_iter().map(|(at, path)| {
            let resource = (at.statement_index == body[at.block].statements.len()).then(|| match &body[at.block].terminator().kind {
                rustc_middle::mir::TerminatorKind::Call { destination, .. } =>
                    crate::facts::value_flow::always_needs_drop(tcx, destination.ty(body, tcx).ty, body.typing_env(tcx)),
                _ => false,
            }).unwrap_or(false);
            (at, (path, resource))
        }).collect(),
        vec_elements: BTreeSet::new(),
        constant_returns: BTreeSet::new(),
        static_references: BTreeSet::new(),
        
        temp_drop_paths: BTreeMap::new(),
        // (By the arrow record's own effect: a borrow the facts give no
        // `Borrow` of that holder to, a guard's autoderef. And a value moved
        // or copied into such a call, `i` into the `Range` of `s[0..i]`.)
        operator_borrows_at: model.arrow_records.iter().filter_map(|r| match (&r.arrow, r.effect.as_ref()) {
            (Arrow::Borrow { holder, .. } | Arrow::Move { to: holder, .. } | Arrow::Copy { to: holder, .. }, Some(effect)) =>
                crate::facts::draw_model::operator_borrower_at(tcx, body, holder)
                .map(|call| (holder.clone(), r.at.clone(), effect.occurrence.at, call)),
            _ => None,
        }).flat_map(|(holder, at, effect_at, call)| at.into_iter().chain([effect_at]).map(move |at| ((at, holder.clone()), call.clone())).collect::<Vec<_>>()).collect(),
        
        protocol_calls: BTreeSet::new(),
        scope_end_sites: {
            use rustc_middle::mir::{Location, StatementKind, TerminatorKind};
            let mut sites: BTreeMap<rustc_middle::mir::Local, BTreeSet<Location>> = BTreeMap::new();
            for &bb in running.keys() {
                let data = &body.basic_blocks[bb];
                for (statement_index, st) in data.statements.iter().enumerate() {
                    if let StatementKind::StorageDead(local) = st.kind {
                        sites.entry(local).or_default().insert(Location { block: bb, statement_index });
                    }
                }
                match &data.terminator().kind {
                    TerminatorKind::Drop { place, .. } => { sites.entry(place.local).or_default().insert(body.terminator_loc(bb)); }
                    TerminatorKind::Return => for local in body.args_iter() { sites.entry(local).or_default().insert(body.terminator_loc(bb)); },
                    _ => {}
                }
            }
            sites
        },
        storage_starts: {
            let mut starts: BTreeMap<rustc_middle::mir::Local, BTreeSet<rustc_middle::mir::Location>> = BTreeMap::new();
            for &bb in running.keys() {
                for (statement_index, st) in body.basic_blocks[bb].statements.iter().enumerate() {
                    if let rustc_middle::mir::StatementKind::StorageLive(local) = st.kind {
                        starts.entry(local).or_default().insert(rustc_middle::mir::Location { block: bb, statement_index });
                    }
                }
            }
            starts
        },
        is_fn: { use rustc_hir::def::DefKind; matches!(tcx.def_kind(def_id), DefKind::Fn | DefKind::AssocFn | DefKind::Closure) },
        gives: running.keys().filter(|&&bb| !body.basic_blocks[bb].is_cleanup && !body.return_ty().is_unit()).flat_map(|&bb| {
            body.basic_blocks[bb].statements.iter().enumerate().filter(|(_, s)| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if a.0.as_local() == Some(rustc_middle::mir::RETURN_PLACE)))
                .map(move |(i, _)| Location { block: bb, statement_index: i })
        }).collect(),
        returns: running.keys().any(|&bb| matches!(body.basic_blocks[bb].terminator().kind, rustc_middle::mir::TerminatorKind::Return)),
        running,
        temp_sources: facts.temps.iter().map(|t| (t.local, crate::facts::draw_model::temporary_source_words(&t.what))).collect(),
        model,
    };
    out.static_reference_stores = static_reference_stores(tcx, body);
    // (agg3, D83: a reference into a static, `&PRIMES` returned, names it
    // as a copy out of one does.)
    out.static_sources = out.model.transfers.iter()
        .filter_map(|t| Some((t.at, crate::facts::notes::static_source(tcx, body, t.at).map(|d| tcx.def_path_str(d))
            .or_else(|| t.reference.then(|| out.static_reference_stores.get(&t.at).cloned()).flatten())?))).collect();
    out.boundary_hirs = boundary_hirs(tcx, body, &out.model);
    (out.vec_elements, out.constant_returns, out.static_references) = returned_parts(tcx, body, &out.model.transfers);
    out.temp_drop_paths = temp_drop_paths(tcx, body, facts, &out.model, &out.arm_labels, &out.macro_branches);
    out.wild_params = wild_params(tcx, body, def_id, out.caller_borrow_lasts());
    out.protocol_calls = out.model.arrow_records.iter().filter(|r| r.protocol.is_some() || r.from_protocol.is_some())
        .flat_map(|r| [r.call.as_deref().filter(|_| r.protocol.is_some()), r.from_call.as_deref().filter(|_| r.from_protocol.is_some())])
        .flatten().map(|c| { let c = c.trim_end_matches("()"); c.rsplit("::").next().unwrap_or(c).to_owned() })
        // (Operator calls are named by their symbol, `[]`: the protocol's
        // own trait methods, which a loan's holder names.)
        .chain(out.model.arrow_records.iter().flat_map(|r| [r.protocol, r.from_protocol]).flatten().flat_map(|p| match p {
            "index" => &["index", "index_mut"][..],
            "deref" => &["deref", "deref_mut"][..],
            "for-loop" => &["into_iter", "next"][..],
            "try" => &["branch", "from_residual"][..],
            "closure-call" => &["call", "call_mut", "call_once"][..],
            _ => &[][..],
        }).map(|m| (*m).to_owned())).collect();
    out
}

/// N2: the notes a body's dots carry where the figure draws less than
/// what runs. A `let … else` binding's dot (the store's MIR occurrence on
/// the binding's place) says it applies only if the pattern matched. Each
/// loop's one-pass note goes on the first dot of a pass (as rows go, then
/// left to right), preferring a place the loop declares or that exists
/// before it, then any dot on its rows outside the loops inside it, then
/// any on its rows.
fn body_notes(body: &SingleBody, dots: &mut [SingleDot], source_to_panel: &BTreeMap<usize, usize>, rows: &SvgRows) {
    let index = body.function.body.index;
    let line = |d: &SingleDot| rows.model_row(SvgRow(d.row)).0;
    for store in &body.let_else_stores {
        // (c6_08: drawn on the `};` row, the binding's dot says where the
        // pattern is.)
        let pattern = (store.pattern_row != store.row).then(|| *source_to_panel.get(&store.pattern_row).unwrap_or(&store.pattern_row));
        let note = titles::DotNote::LetElseSuccess(pattern);
        for d in dots.iter_mut().filter(|d| d.body == index && d.locals.contains(&store.local) && d.at.contains(&store.at)) {
            if !d.notes.iter().any(|n| matches!(n, titles::DotNote::LetElseSuccess(_))) { d.notes.push(note.clone()); }
        }
    }
    for lp in &body.loop_notes {
        let nested = |l: usize| lp.nested.iter().any(|&(h, e)| (h..=e).contains(&l));
        let before: BTreeSet<u64> = dots.iter().filter(|d| d.body == index && line(d) < lp.head).map(|d| d.hash).collect();
        let best = dots.iter().enumerate().filter(|(_, d)| d.body == index).filter_map(|(i, d)| {
            let l = Some(line(d)).filter(|l| (lp.head..=lp.end).contains(l))?;
            let in_pass = (lp.pass.0..=lp.pass.1).contains(&l) || l == lp.head && !d.locals.is_disjoint(&lp.pattern);
            let own = !d.locals.is_disjoint(&lp.declared) || before.contains(&d.hash);
            let tier = if in_pass && own && !nested(l) { 0 } else if !nested(l) { 1 } else { 2 };
            Some(((tier, d.row, d.x), i))
        }).min();
        let Some(((tier, ..), i)) = best else { continue };
        let mut text = if lp.at_most_once && lp.always_enters {
            crate::svg_generator::hover_messages::approx_note_loop_once()
        } else {
            crate::svg_generator::hover_messages::approx_note_loop(lp.declares, lp.at_most_once)
        };
        // (On a row of a loop inside it, the note names its loop.)
        if tier == 2 {
            let Some(head) = source_to_panel.get(&lp.head) else { continue };
            text = text.replacen("this loop", &format!("the loop at L{head}"), 1);
        }
        dots[i].push_note_once(titles::DotNote::Loop(text));
        if lp.iterator_exhaustion {
            dots[i].push_note_once(titles::DotNote::Loop("If the iterator's next() returns None, the loop ends.".to_owned()));
        }
    }
}

/// The marks merged into one dot of a column (`render_with`): their
/// event kinds and sentences, whether it is drawn as a drop, and the
/// fork or join anchor it sits at (`(is a join, branch key)`).
/// G5: "a", "a and b", "a, b and c".

/// G6: where a dot's clause's effect runs: the MIR location's
/// reverse-postorder block and statement (`BodyModel::exec_key`), then 0
/// for the statement itself, 1 for a loan end after it, 2 for what the
/// boundary says after its effects (its scope end). A merged dot lists its
/// clauses in this order (`ordered_lines`).
type LineKey = (usize, usize, u8);

/// A merged dot's clauses in the order their effects run. A clause with no
/// MIR occurrence of its own (`None`: a description of the state, a note)
/// stays after the clauses it was composed after, so it keeps the latest
/// key before it; one before every keyed clause stays first.
fn ordered_lines(lines: Vec<String>, keys: &[Option<LineKey>], metas: Vec<LineMeta>) -> Vec<(String, LineMeta)> {
    let mut latest: Option<LineKey> = None;
    let mut metas_iter = metas.into_iter();
    let mut keyed: Vec<(Option<LineKey>, usize, String, LineMeta)> = lines.into_iter().enumerate().map(|(i, line)| {
        let own = keys.get(i).copied().flatten();
        latest = latest.max(own);
        let meta = metas_iter.next().unwrap_or_default();
        (own.or(latest), i, line, meta)
    }).collect();
    // A signature is context for both paths, not a later event.
    keyed.sort_by_key(|(key, i, _, m)| (!m.signature_note, *key, *i));
    keyed.into_iter().map(|(_, _, line, meta)| (line, meta)).collect()
}

/// S4: structured loop-exit metadata carried on a clause from where
/// `exit_condition` / `scope::exit_text` / `scope::drop_text` builds it,
/// replacing the exit post-pass English parser and drop-flag string scans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoopExitKind {
    Continue,
    Break,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum AcquireKind { Plain { subject: String }, Reassign { subject: String } }

impl AcquireKind {
    fn subsumes(&self, other: &AcquireKind) -> bool {
        matches!((self, other), (AcquireKind::Reassign { subject: r }, AcquireKind::Plain { subject: a }) if r == a || r.trim_start_matches('*') == a.as_str())
    }
}


#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct LineMeta {
    signature_note: bool,
    loop_back: bool,
    /// Index into this body's MIR transfers, including margin receipts.
    transport: Option<usize>,
    conditional_payload: bool,
    loop_exit: Option<(LoopExitKind, usize)>,
    scope_here: bool,
    scope_detail: scope::ScopeDetail,
    exit_route: Option<(String, String)>,
    bare_exit: Option<String>,
    states_drop: bool,
    definite_drop_here: bool,
    exit_core: Option<String>,
    explicit_break: bool,
    normal_scope_wrapped: bool,
    panic_leg: bool,
    acquire_kind: Option<AcquireKind>,
    trailing_note: bool,
    /// txfix23 (C030): a `ChainFail*` note, on what happens where this row's
    /// `if` condition turns out false: never qualified with that `if`'s own
    /// body path ("On the If path: … turns out false, … the body is skipped").
    fail_path_note: bool,
    /// A long reborrow already names both participants and the restriction.
    /// Use a short branch heading when the arm supplies a path prefix.
    compact_arm: bool,
    unwind_note: bool,
    bare_temp_scope: bool,
    temp_dropped_by_creator: bool,
    qualifiers: Vec<PathQualifier>,
    leg_qualifier: bool,
    /// txfix17: the line before its leg's path was put in front of it
    /// (`lead_with_path`), so a later pass that knows the path more
    /// exactly can say it instead.
    path_led: Option<String>,
    depending_on_path: bool,
    kind: StmtKind,
    clauses: Vec<Clause>,
    /// Additional `LineKey`s from identical deduplicated lines (e.g. duplicated
    /// or-pattern guard copies) so the line's tokens credit every copy's effects.
    extra_keys: Vec<LineKey>,
    /// S5 (`RV3_CONTRACT=1`): what the line states (`statement::StmtTokens`),
    /// carried to its serialized line's `data-rv-stmt` entry.
    tokens: Vec<String>,
}

impl LineMeta {
    fn absorb_claims(&mut self, other: &Self) {
        for t in other.tokens.iter().filter(|t| t.starts_with('@')) {
            if !self.tokens.contains(t) {
                self.tokens.push(t.clone());
            }
        }
        for c in &other.clauses {
            if self.clauses.is_empty() {
                self.tokens.extend(c.tokens.0.iter().filter(|t| t.starts_with('@'))
                    .map(|t| crate::svg_generator::svg_frontend::statement::unranged(t)));
            } else {
                crate::svg_generator::svg_frontend::statement::carry_claims(&mut self.clauses, c);
            }
        }
    }
}

fn line_to_statement(text: &str, meta: &LineMeta, bullet: bool) -> Statement {
    let mut clauses = if !meta.clauses.is_empty() { meta.clauses.clone() } else { vec![Clause::new(text)] };
    // (S5: the line's tokens go on each of its clauses that has none of its own.)
    for c in &mut clauses {
        if c.tokens.0.iter().all(|t| t.starts_with('@')) {
            c.tokens.0.extend(meta.tokens.iter().filter(|t| !t.starts_with('@')).cloned());
        }
    }
    if let Some(c) = clauses.first_mut() {
        // Only a raw single line has an implicit one-to-one mapping.
        // An id without clause provenance cannot inherit clause zero.
        c.tokens.0.extend(meta.tokens.iter().filter(|t| t.starts_with('@')).map(|t| {
            if meta.clauses.is_empty() { t.clone() }
            else { crate::svg_generator::svg_frontend::statement::unranged(t) }
        }));
    }
    let mut kind = meta.kind.clone();
    kind.normalize_display();
    Statement { bullet, panic_leg: meta.panic_leg, qualifiers: meta.qualifiers.clone(), leg_qualifier: meta.leg_qualifier, depending_on_path: meta.depending_on_path, kind, clauses,
        tokens: crate::svg_generator::svg_frontend::statement::StmtTokens::default() }
}

fn rendered_line(text: &str, meta: &LineMeta) -> String {
    line_to_statement(text, meta, false).render_unbulleted()
}

/// Task A: the model identities a painted mark stands for (written as
/// `rv_attrs::IDENTITY_ATTRS`): its sites in the body's arena, the fact
/// effects and loans it states, and, for a clause with no site of its own,
/// where the clause comes from (`origins`: a syntax-only annotation, a
/// release note on the lender). Nothing is filled in from a nearby mark.
#[derive(Default, Clone, Debug)]
struct MarkIdentity {
    sites: Vec<SiteId>,
    effects: Vec<EffectId>,
    loans: BTreeSet<usize>,
    origins: Vec<&'static str>,
}

impl MarkIdentity {
    fn site(&mut self, site: SiteId) {
        if !self.sites.contains(&site) { self.sites.push(site); }
    }

    fn effect(&mut self, token: EffectId) {
        if !self.effects.contains(&token) { self.effects.push(token); }
    }

    fn origin(&mut self, origin: &'static str) {
        if !self.origins.contains(&origin) { self.origins.push(origin); }
    }

    fn extend(&mut self, other: &MarkIdentity) {
        for s in &other.sites { self.site(*s); }
        for e in &other.effects { self.effect(e.clone()); }
        self.loans.extend(other.loans.iter().copied());
        for o in &other.origins { self.origin(o); }
    }

    /// A boundary's sites, effect occurrences, loans, and the loan ends
    /// and last uses it states.
    fn boundary(&mut self, model: &BodyModel, b: &ModelBoundary) {
        for s in &b.sites {
            self.site(*s);
            // (A structural boundary's site names the fact effect it
            // stands for: a cleanup drawn on its scope's rows.)
            for e in &model.sites.get(*s).effects { self.effect(model.effect_ids[e.0 as usize].0.clone()); }
        }
        for o in &b.occurrences { self.effect(o.id.clone()); }
        // (The drops sampled here, by their own occurrences and, where the
        // fact layer names it, their exact dropped place: one `Drop`
        // terminator can drop several elaborated fields.)
        for d in &b.drops {
            for (id, _) in model.effect_ids.iter().filter(|(id, _)| id.occurrence == d.occurrence && id.role == Fx::Drop
                && d.place.as_ref().is_none_or(|place| matches!(&id.slot, crate::facts::effects::EffectSlot::Place(p) if p == place))) {
                self.effect(id.clone());
            }
        }
        // (An effect kind the boundary states with no fact effect of its
        // own says why: there is no MIR statement for it, or no `EffectId`
        // was made for it.)
        let mine: BTreeSet<EffectIx> = b.sites.iter().flat_map(|s| model.sites.get(*s).effects.iter().copied())
            .chain(b.occurrences.iter().map(|o| o.ix)).collect();
        let has = |kind: Fx| mine.iter().any(|e| model.effect_ids[e.0 as usize].0.role == kind)
            || (kind == Fx::Drop && !b.drops.is_empty());
        for kind in b.effects.iter().copied().filter(|k| !has(*k)) {
            self.origin(match (kind, b.structure) {
                (Fx::Init, "fn_entry" | "fn_entry_field") => "argument",
                (Fx::ScopeEnd, "fn_exit") => "fn_exit",
                (Fx::ValueTransfer, _) => "value_transfer_without_effect_id",
                _ => "effect_kind_without_occurrence",
            });
        }
        self.loans.extend(b.loans.iter().copied());
        for &i in b.ends.iter().chain(&b.last_uses) { self.end(model, i); }
    }

    /// A loan end (`BodyModel::ends`): its loan and its fact effects (the
    /// `BorrowEnd` / `HoldEnd` at its occurrence, of that loan).
    fn end(&mut self, model: &BodyModel, index: usize) {
        let end = &model.ends[index];
        self.loans.insert(end.loan);
        let role = if end.hold_end { Fx::HoldEnd } else { Fx::BorrowEnd };
        for (id, _) in model.effect_ids.iter().filter(|(id, _)| id.occurrence == end.occurrence && id.role == role
            && !matches!(&id.slot, crate::facts::effects::EffectSlot::Loan(l) if l.loan != end.loan)) {
            self.effect(id.clone());
        }
    }

    /// The same, as its element carries it.
    fn identity(&self, body: u32) -> Identity {
        let mut i = Identity::default();
        i.sites = self.sites.iter().map(|s| (body, *s)).collect();
        i.effects.clone_from(&self.effects);
        i.loans = self.loans.iter().copied().collect();
        i.origins = self.origins.iter().map(|o| rv_attrs::Origin::Named(o)).collect();
        i
    }
}

/// Task C (S4 structured): drop a bare scope end beside the same exit's full one.
fn exit_scope_subsumed(lines: Vec<(String, LineMeta)>) -> Vec<(String, LineMeta)> {
    let full_routes: BTreeSet<(String, String)> = lines.iter()
        .filter(|(_, m)| m.scope_detail == scope::ScopeDetail::WithSemicolon)
        .filter_map(|(_, m)| m.exit_route.clone()).collect();
    let subsumed = |m: &LineMeta| m.scope_detail == scope::ScopeDetail::Bare && m.exit_route.as_ref().is_some_and(|r| full_routes.contains(r));
    // (S5: the full line states what the bare one did.)
    let gone: Vec<(Option<(String, String)>, Vec<String>)> = lines.iter().filter(|(_, m)| subsumed(m)).map(|(_, m)| (m.exit_route.clone(), m.tokens.clone())).collect();
    let mut kept: Vec<(String, LineMeta)> = lines.into_iter().filter(|(_, m)| !subsumed(m)).collect();
    for (route, tokens) in gone {
        if let Some((_, m)) = kept.iter_mut().find(|(_, m)| m.scope_detail == scope::ScopeDetail::WithSemicolon && m.exit_route == route) {
            absorb_tokens(&mut m.tokens, &tokens);
        }
    }
    kept
}

/// S5: adds `from`'s statement tokens to `into` (a line merged into it).
fn absorb_tokens(into: &mut Vec<String>, from: &[String]) {
    for t in from {
        // Raw absorption (subsumption, notes) has no proposition
        // mapping. Only absorb_claims can preserve a matched range.
        if into.contains(t) { continue; }
        let token = if t.starts_with('@') {
            crate::svg_generator::svg_frontend::statement::unranged(t)
        } else { t.clone() };
        if !into.contains(&token) { into.push(token); }
    }
}

/// S4: merge a single dot's ordered, structured lines via `statement::serialize_tooltip_tagged`.
fn merge_single_dot_lines(
    lines: Vec<(String, LineMeta)>,
    notes: &[titles::DotNote],
    dead: bool,
) -> String {
    let loop_back = lines.iter().any(|(_, meta)| meta.loop_back);
    let mut items: Vec<(String, LineMeta)> = Vec::new();
    for (text, meta) in lines {
        let rendered = rendered_line(&text, &meta);
        if rendered.is_empty() { continue; }
        match items.last_mut() {
            // (S5: a repeated line states the same; its tokens are the kept one's too.)
            Some((p, pm)) if rendered_line(p, pm) == rendered => {pm.absorb_claims(&meta); absorb_tokens(&mut pm.tokens, &meta.tokens)},
            _ => items.push((text, meta)),
        }
    }
    if let Some(by) = items.iter().position(|(_, m)| m.temp_dropped_by_creator) {
        let gone: Vec<String> = items.iter().filter(|(_, m)| m.bare_temp_scope).flat_map(|(_, m)| m.tokens.clone()).collect();
        absorb_tokens(&mut items[by].1.tokens, &gone);
        items.retain(|(_, m)| !m.bare_temp_scope);
    }
    let reassigns: Vec<(AcquireKind, String)> = items.iter().filter_map(|(_, m)| {
        let k = m.acquire_kind.as_ref().filter(|k| matches!(k, AcquireKind::Reassign { .. }))?.clone();
        Some((k, line_to_statement("", m, false).qualifier_key()))
    }).collect();
    if !reassigns.is_empty() {
        let subsumed_by = |m: &LineMeta| m.acquire_kind.as_ref().filter(|k| matches!(k, AcquireKind::Plain { .. })).and_then(|a| {
            let qk = line_to_statement("", m, false).qualifier_key();
            reassigns.iter().find(|(r, rqk)| *rqk == qk && r.subsumes(a)).map(|(r, rqk)| (r.clone(), rqk.clone()))
        });
        let gone: Vec<((AcquireKind, String), Vec<String>)> = items.iter().filter_map(|(_, m)| subsumed_by(m).map(|by| (by, m.tokens.clone()))).collect();
        items.retain(|(_, m)| subsumed_by(m).is_none());
        for ((r, rqk), tokens) in gone {
            if let Some((_, m)) = items.iter_mut().find(|(_, m)| m.acquire_kind.as_ref() == Some(&r) && line_to_statement("", m, false).qualifier_key() == rqk) {
                absorb_tokens(&mut m.tokens, &tokens);
            }
        }
    }
    drop_redundant_held_lines(&mut items);
    if let Some(i) = items.iter().position(|(_, m)| m.trailing_note) {
        let (mut note, nmeta) = items.remove(i);
        if !nmeta.qualifiers.is_empty() {
            if let Some(rest) = note.strip_prefix("On this path ") { note = rest.to_owned(); }
        }
        match items.as_mut_slice() {
            [(only, ometa)] => {
                if ometa.clauses.is_empty() {
                    // The original single clause still owns its proof.
                    // The appended sentence has its own tokens below.
                    let mut first = Clause::new(only.trim_end().trim_end_matches('.'));
                    ometa.tokens.retain(|token| {
                        if token.starts_with("@binding:") {
                            first.tokens.0.push(token.clone());
                            false
                        } else { true }
                    });
                    ometa.clauses.push(first);
                }
                // (S5: the note's clause keeps the note's tokens.)
                let mut note_clause = Clause::new(rendered_line(&note, &nmeta));
                note_clause.tokens.0 = nmeta.tokens.clone();
                ometa.clauses.push(note_clause);
            }
            _ => items.push((note, nmeta)),
        }
    }
    let multi = items.len() > 1;
    let mut stmts: Vec<Statement> = Vec::new();
    if dead {
        stmts.push(Statement::plain(if loop_back {
            "The loop can repeat. Only the exit here is unreachable. Rust still checks that exit."
        } else {
            "This path never runs. Rust's borrow checker still checks it. The following describes the checked path only."
        }));
    }
    let qualifies = |note: &&titles::DotNote| matches!(note, titles::DotNote::LetElseSuccess(_));
    let push_notes = |stmts: &mut Vec<Statement>, filter: bool| {
        for note in notes.iter().filter(|n| qualifies(n) == filter) {
            for line in note.text().split("&lt;br&gt;").filter(|l| !l.trim().is_empty()) {
                stmts.push(Statement::plain(line));
            }
        }
    };
    push_notes(&mut stmts, true);
    stmts.extend(items.into_iter().map(|(text, meta)| line_to_statement(&text, &meta, multi)));
    push_notes(&mut stmts, false);
    crate::svg_generator::svg_frontend::statement::serialize_tooltip_tagged(&stmts).0
}

fn lower_first(text: &str) -> String {
    // (Only a plain capitalized word: "RustViz" and "Vec::new" are names.)
    let word = text.split_whitespace().next().unwrap_or("").trim_end_matches([',', ':', ';', '.']);
    let mut chars = text.chars();
    match chars.next() {
        Some(c) if c.is_ascii_uppercase() && word.chars().skip(1).all(|c| c.is_ascii_lowercase()) => c.to_ascii_lowercase().to_string() + chars.as_str(),
        _ => text.to_owned(),
    }
}

impl SingleBody {
}

/// trim1: drop unprefixed "`h` held this borrow." clauses when another clause on
/// the same tooltip already names `h` as a holder or user of that borrow (or is
/// an earlier identical "`h` held this borrow." on the same path condition),
/// absorbing any statement tokens into the surviving clause so contract checks
/// keep the end's tag.
fn drop_redundant_held_lines(items: &mut Vec<(String, LineMeta)>) {
    fn rsplit_outside_spans<'a>(s: &'a str, needle: &str) -> Option<(&'a str, &'a str)> {
        let span = crate::svg_generator::hover_messages::SPAN_BEGIN;
        let mut i = 0;
        let mut last = None;
        while i < s.len() {
            if s[i..].starts_with(span) {
                i += span.len();
                continue;
            }
            if s[i..].starts_with(needle) { last = Some(i); }
            i += s[i..].chars().next().map_or(1, char::len_utf8);
        }
        let pos = last?;
        Some((&s[..pos], &s[pos + needle.len()..]))
    }

    fn parse_held(text: &str, rendered: &str) -> Option<(String, String)> {
        if text.starts_with("For the ") || rendered.contains("For the ") { return None; }
        let r_before = rendered.strip_suffix(" held this borrow.")
            .or_else(|| rendered.strip_prefix("The borrow checker includes this loan among the possible sources of ")?.strip_suffix('.'))?;
        let (cond, who) = if let Some((q, w)) = rsplit_outside_spans(r_before, ": ") {
            (q, w)
        } else if r_before.starts_with("If ") || r_before.starts_with("On ") {
            rsplit_outside_spans(r_before, ", ")?
        } else {
            ("", r_before)
        };
        if who.is_empty() { return None; }
        let norm_cond = strip_html_spans(cond).trim().trim_end_matches([':', ',']).trim().to_owned();
        Some((norm_cond, who.to_owned()))
    }

    fn names_holder_or_user(other: &str, who: &str) -> bool {
        let h_lc = lower_first(who);
        // Check each holder phrase in `who` (e.g. "`a` or `b`").
        who.split(" or ").all(|part| {
            let p = part.trim();
            let p_lc = lower_first(p);
            if p.is_empty() { return false; }
            other.contains(&format!("while {p_lc} is in use"))
                || other.contains(&format!("while {p} is in use"))
                || other.contains(&format!("{p} was last used at L"))
                || other.contains(&format!(" by {p_lc} on this path"))
                || other.contains(&format!("after {p_lc}'s last use"))
                || other.contains(&format!("until {p_lc}'s last use"))
                || other.contains(&format!("through {p_lc}'s last use"))
                || other.contains(&format!("{p} uses this borrow for the last time here"))
                || other.contains(&format!("its holder {p_lc} doesn't use it again"))
                || other.contains(&format!("its holder, {p_lc}, doesn't use it again"))
                || other.contains(&format!("{p} doesn't use this borrow again"))
                || other.contains(&format!("{p} isn't used while it holds this borrow"))
                || other.contains(&format!("{p} isn't used while it holds a reference derived from this borrow"))
                || other.contains(&format!("{p} is given another reference here"))
                || other.contains(&format!("{p} no longer borrows "))
                || other.contains(&format!("{p_lc} no longer borrows "))
                || other.contains(&format!("borrowed by {p_lc};"))
                || other.contains(&format!("borrowed by {p_lc}."))
                || other.contains(&format!("borrowed by {p_lc} "))
                || other.ends_with(&format!("borrowed by {p_lc}"))
                || other.contains(&format!("{p}'s immutable borrow ends"))
                || other.contains(&format!("{p}'s mutable borrow ends"))
                || other.contains(&format!("{p}'s shared borrow ends"))
        }) && !h_lc.is_empty()
    }

    let rendered: Vec<String> = items.iter().map(|(t, m)| rendered_line(t, m)).collect();
    let parsed: Vec<Option<(String, String)>> = items.iter().zip(&rendered)
        .map(|((t, _), r)| parse_held(t, r))
        .collect();
    let mut absorb_into: Vec<Option<usize>> = vec![None; items.len()];
    for i in 0..items.len() {
        let Some((cond, who)) = &parsed[i] else { continue };
        // 1. Another non-held sentence on this tooltip already names `who` as holder/user.
        let holder_line = (0..items.len()).find(|&j| j != i && parsed[j].is_none() && names_holder_or_user(&rendered[j], who));
        if let Some(j) = holder_line {
            absorb_into[i] = Some(j);
            continue;
        }
        // 2. An earlier kept held-line on this tooltip states the same holder under the same path condition.
        let dup_line = (0..i).find(|&j| absorb_into[j].is_none()
            && parsed[j].as_ref().is_some_and(|(cj, wj)| cj == cond && lower_first(wj) == lower_first(who)));
        if let Some(j) = dup_line {
            absorb_into[i] = Some(j);
        }
    }
    if absorb_into.iter().all(Option::is_none) { return; }
    for i in 0..items.len() {
        if let Some(target) = absorb_into[i] {
            let tokens = items[i].1.tokens.clone();
            absorb_tokens(&mut items[target].1.tokens, &tokens);
        }
    }
    let mut idx = 0usize;
    items.retain(|_| { let keep = absorb_into[idx].is_none(); idx += 1; keep });
}

/// A holder as a sentence's subject (the `for` loop's iterator has no name).
/// A phrase whose backticked parts are set in code font (D22's "the `?`
/// operator").
fn with_code_spans(text: &str) -> String {
    text.split('`').enumerate().map(|(i, part)| if i % 2 == 1 { styled_name_html(part) } else { part.to_owned() }).collect()
}

#[derive(Default)]
struct ModelArrows {
    /// Each with its row; where its ends stand (by its id and the column); and
    /// their height, where that isn't the row's.
    events: Vec<(usize, crate::svg_generator::data::GivenArrow)>,
    ends: BTreeMap<(usize, u64), i64>,
    end_ys: BTreeMap<(usize, u64), i64>,
    /// What each stands for.
    identities: BTreeMap<usize, Identity>,
    /// Where something is handed to the caller, and the rows it leaves on.
    to_caller: BTreeSet<(rustc_hir::def_id::DefIndex, Location)>,
    caller_rows: BTreeSet<(rustc_hir::def_id::DefIndex, usize)>,
}

/// Task E: each painted dot's position under every site it stands for,
/// by body and column: its x, its y, the y of its row, and how the dot
/// stands for the site (`tier`): 0, one of its sites or a phase of the same
/// instruction (`FlowRole::Within`); 1, an observation `Derived` from one
/// (a loop exit's copy); 2, the place's site of a fact effect its clauses
/// state (a loan end merged into a holder's dot). An endpoint is the dot
/// of the lowest tier.
// One compiler place can be drawn in more than one registered column.
// Keep the registration as well as the compiler identity so their anchors
// stay separate even when their places or display labels coincide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct DotColumn(PlaceIx, u64);

/// The dots a point of the MIR does something at, per column.
type Doers = BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn), Vec<(rustc_middle::mir::Location, i64, i64, Does)>>;

/// What an instruction does to the column on whose dot it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does { Something, Gets, GetsBack }

type SiteDots = BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn), ColumnDots>;

/// A column's dots under the sites they stand for. All sites at one
/// instruction have the same ones.
struct ColumnDots {
    place: PlaceIx,
    at: BTreeMap<rustc_middle::mir::Location, Vec<(i64, i64, i64, u8)>>,
    /// The painted sites at which an effect happens.
    acting: Vec<SiteId>,
}
impl ColumnDots {
    fn get(&self, model: &BodyModel, site: SiteId) -> Option<&[(i64, i64, i64, u8)]> {
        if model.sites.get(site).place != self.place { return None; }
        self.at.get(&site_location(model, site)?).map(Vec::as_slice)
    }
    fn acting<'a>(&'a self, model: &'a BodyModel) -> impl Iterator<Item = (SiteId, &'a [(i64, i64, i64, u8)])> + 'a {
        self.acting.iter().filter_map(|&s| Some((s, self.get(model, s)?)))
    }
}

/// The MIR instruction a site observes or acts at.
fn site_location(model: &BodyModel, site: SiteId) -> Option<rustc_middle::mir::Location> {
    match &model.sites.get(site).origin {
        SiteOrigin::Effect { effect, .. } => Some(model.effect_ids[effect.0 as usize].0.occurrence.at),
        SiteOrigin::Mir { point: SegmentPoint::Before(at) | SegmentPoint::After(at) | SegmentPoint::Edge { from: at, .. }, .. } => Some(*at),
        _ => None,
    }
}

/// Task E: the painted dot an arrow's end is drawn at, as `(x, y)`: the
/// dot of the column standing for one of the end's exact sites, the first
/// of `arrow_identity`'s tiers that is painted, at its lowest `SiteDots`
/// tier; else a dot that
/// stands for the same MIR instruction (a loan end on the edge out of the
/// `c = &mut b` it follows). A site painted on dots of several rows is
/// drawn at the one on the arrow's own row (`row_y`). Never a dot found by
/// the column's name and row alone: an end with no painted site is
/// `Err` with why, for the census (`RV3_ARROW_ENDPOINTS`).
fn painted_end(model: &BodyModel, painted: Option<&ColumnDots>, tiers: &[Vec<SiteId>], row_y: i64)
    -> Result<(i64, i64), &'static str> {
    if tiers.is_empty() { return Err("no_sites"); }
    let mut why = "unpainted";
    for sites in tiers {
        match painted_site(model, painted, sites, row_y) {
            Ok(at) => return Ok(at),
            Err("ambiguous") => why = "ambiguous",
            Err(_) => {}
        }
    }
    Err(why)
}

/// lfJ (D42): where a column that has no painted dot on or above `row_y`
/// first receives a value below it: its one painted receipt (an `Init`, a
/// move, copy or borrow into it) on the nearest row after `row_y`.
fn first_receipt_below(model: &BodyModel, painted: Option<&ColumnDots>, row_y: i64) -> Option<(i64, i64)> {
    use crate::facts::effects::EffectKind;
    let painted = painted?;
    if painted.at.values().flatten().any(|p| p.2 <= row_y) { return None; }
    let receipt = |s: SiteId| model.sites.get(s).effects.iter().any(|e| matches!(model.effect_ids[e.0 as usize].0.role,
        EffectKind::Init | EffectKind::Move | EffectKind::Copy | EffectKind::Borrow));
    let mut at: Vec<(i64, i64, i64)> = painted.acting(model).filter(|(s, _)| receipt(*s)).flat_map(|(_, at)| at.iter())
        .filter(|p| p.3 == 0).map(|p| (p.2, p.0, p.1)).collect();
    at.sort();
    at.dedup();
    let first = at.first()?.0;
    match at.iter().filter(|p| p.0 == first).collect::<Vec<_>>().as_slice() {
        [one] => Some((one.1, one.2)),
        _ => None,
    }
}

/// `painted_end` for one tier of an end's sites.
fn painted_site(model: &BodyModel, painted: Option<&ColumnDots>, sites: &[SiteId], row_y: i64)
    -> Result<(i64, i64), &'static str> {
    let Some(painted) = painted else { return Err("unpainted") };
    let pick = |all: Vec<(i64, i64, i64, u8)>| -> Option<Result<(i64, i64), &'static str>> {
        let tier = all.iter().map(|p| p.3).min()?;
        let mut at: Vec<(i64, i64, i64)> = all.iter().filter(|p| p.3 == tier).map(|p| (p.0, p.1, p.2)).collect();
        at.sort();
        at.dedup();
        let on_row: Vec<&(i64, i64, i64)> = at.iter().filter(|p| p.2 == row_y).collect();
        Some(match (at.as_slice(), on_row.as_slice()) {
            ([one], _) => Ok((one.0, one.1)),
            (_, [one]) => Ok((one.0, one.1)),
            _ => Err("ambiguous"),
        })
    };
    let exact: Vec<(i64, i64, i64, u8)> = sites.iter().filter_map(|&s| painted.get(model, s)).flatten().copied().collect();
    if let Some(found) = pick(exact) { return found; }
    let locations: BTreeSet<rustc_middle::mir::Location> = sites.iter().filter_map(|&s| site_location(model, s)).collect();
    let same: Vec<(i64, i64, i64, u8)> = locations.iter().filter_map(|l| painted.at.get(l)).flatten().copied().collect();
    pick(same).unwrap_or(Err("unpainted"))
}

/// Task A: an arrow's identity: the effects its records draw, their loans
/// and loan ends, and the sites of its source and destination columns at
/// the effects' occurrences (a column's own effect site, or another effect
/// of the same MIR occurrence on that column: a move's destination is its
/// `Init`).
#[allow(clippy::too_many_arguments)]
fn arrow_identity(model: &BodyModel, body: u32, recs: &[&crate::facts::draw_model::ArrowRecord],
    from: Option<(&str, &crate::facts::draw_model::PlaceModel)>, to: Option<(&str, &crate::facts::draw_model::PlaceModel)>,
    lends: bool, table: &StateTable, function: FunctionStart, receipt: Option<SiteId>) -> (Identity, Vec<Vec<SiteId>>, Vec<Vec<SiteId>>) {
    let mut id = MarkIdentity::default();
    let mut occurrences = Vec::new();
    // Attribute tokens historically follow the records' diagnostic-location
    // order. Preserve that presentation order here; identity and site joins
    // below still use the compiler locations and effects.
    let mut emitted = recs.to_vec();
    emitted.sort_by_cached_key(|r| (r.arrow.clone(), r.ends.clone(), r.at.map(|at| format!("{at:?}"))));
    for rec in emitted {
        if let Some(effect) = &rec.effect {
            id.effect(effect.clone());
            if !occurrences.contains(&effect.occurrence) { occurrences.push(effect.occurrence); }
        }
        if let Some(loan) = rec.loan { id.loans.insert(loan); }
        for &end in &rec.ends { if end < model.ends.len() { id.end(model, end); } }
    }
    if id.effects.is_empty() { id.origin("arrow_without_effect"); }
    // (Task E: else an effect of the place at the arrow's MIR instruction:
    // a call result's `Init` on the return edge is drawn at the
    // destination's `Init` of that call, and a record with no effect of its
    // own, a borrow stored by a call, at its location.)
    let source_at: BTreeSet<Location> = occurrences.iter().map(|o| o.at)
        .chain(recs.iter().filter(|r| r.effect.is_none()).filter_map(|r| r.at.clone()))
        .chain(recs.iter().flat_map(|r| r.source_stores.iter().cloned())).collect();
    // (A call's result is received where its value is stored in the
    // destination, `Some(f())`'s aggregate; a value moved through a
    // temporary, `*m = s3`, at the store its value is traced through.)
    // (And the transport's proven final store, `TransportProof::final_at`.)
    let destination_at: BTreeSet<Location> = source_at.iter().cloned()
        .chain(recs.iter().flat_map(|r| r.destination_stores.iter().cloned()))
        .chain(model.transfers.iter()
            .filter(|t| t.proof.effects.iter().any(|e| recs.iter().any(|r| r.effect.as_ref() == Some(e))))
            .filter_map(|t| t.proof.final_at.clone())).collect();
    // (A borrow with no effect of its own, one a call stores in a holder:
    // the lender's `Borrow` of its loan, and the holder's site where its
    // value starts to hold that loan, as the borrow checker counts it.)
    let loan = recs.iter().find_map(|r| r.loan).filter(|_| lends);
    // (A call's operand staged by an earlier statement, `_5 = move s1`
    // before `add(move _5, ..)`: the source acts at that statement.)
    let staged: Vec<&crate::facts::effects::EffectId> = recs.iter().filter_map(|r| r.effect.as_ref()).filter_map(|e| match e.slot {
        crate::facts::effects::EffectSlot::Operand(i) => Some((e.occurrence, i)),
        _ => None,
    }).flat_map(|operand| model.arrow_records.iter().filter(move |r| r.operand_of.contains(&operand)).filter_map(|r| r.effect.as_ref())).collect();
    // (Each end's sites by how closely they are the arrow's: in order, the
    // place's effect sites of the arrow's own effects, of other effects of
    // the same occurrences, of effects at the instructions above, and the
    // loan's.)
    let sites_at = |place: Option<(&str, &crate::facts::draw_model::PlaceModel)>, locations: &BTreeSet<Location>, source: bool| -> Vec<Vec<SiteId>> {
        let Some((_, place)) = place else { return Vec::new() };
        let mut own: Vec<SiteId> = Vec::new();
        let mut same: Vec<SiteId> = Vec::new();
        let mut at: Vec<SiteId> = Vec::new();
        let mut lent: Vec<SiteId> = Vec::new();
        for site in model.sites.of_place(place.place_ix) {
            let SiteOrigin::Effect { effect, .. } = site.origin else { continue };
            let (eid, _) = &model.effect_ids[effect.0 as usize];
            if recs.iter().any(|r| r.effect.as_ref() == Some(eid)) || source && staged.contains(&eid) { own.push(site.id); }
            else if occurrences.contains(&eid.occurrence) { same.push(site.id); }
            else if locations.contains(&eid.occurrence.at) { at.push(site.id); }
            else if source && eid.role == Fx::Borrow
                && matches!(&eid.slot, crate::facts::effects::EffectSlot::Loan(l) if Some(l.loan) == loan) { lent.push(site.id); }
        }
        let held = match loan {
            Some(loan) if !source => {
                let col = RowPlanColumn { places: &model.sites.places[place.place_ix.0 as usize].typed, synthetic: None };
                let holds = |cref: Option<CellRef>| cref.and_then(|c| resolve_cell(table, function, col, c))
                    .is_some_and(|o| o.cell.is_ok_and(|c| c.holds.contains(&loan)));
                model.sites.of_place(place.place_ix).filter(|s| holds(s.after()) && !holds(s.before())).map(|s| s.id).collect()
            }
            _ => Vec::new(),
        };
        [own, same, at, lent, held].into_iter().filter(|t| !t.is_empty()).collect()
    };
    let from_sites = sites_at(from, &source_at, true);
    let to_sites = receipt.map_or_else(|| sites_at(to, &destination_at, false), |id| vec![vec![id]]);
    let first = |tiers: &[Vec<SiteId>]| tiers.first().cloned().unwrap_or_default();
    let mut identity = id.identity(body);
    identity.from = first(&from_sites).into_iter().map(|s| (body, s)).collect();
    identity.to = first(&to_sites).into_iter().map(|s| (body, s)).collect();
    (identity, from_sites, to_sites)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum MadeFnKey {
    InlineClosure(Location),
    Macro(rustc_hir::def_id::DefId),
    Callee(rustc_hir::def_id::DefId, bool),
    ClosureCallee(rustc_hir::def_id::DefId),
    Site(rustc_hir::def_id::DefIndex, Location),
}

fn endpoint_callee<'a>(model: &'a crate::facts::draw_model::BodyModel, ep: &Endpoint) -> Option<&'a str> {
    model.call_info(ep).map(|c| c.name.as_str())
}

fn endpoint_is_macro(model: &crate::facts::draw_model::BodyModel, ep: &Endpoint) -> bool {
    model.call_info(ep).is_some_and(|c| c.is_macro)
}

fn protocol_of_endpoint(body: &SingleBody, ep: &Endpoint) -> Option<Protocol> {
    if ep.is_closure_call() { return None; }
    body.model.call_info(ep).and_then(|c| Protocol::from_tag(c.protocol))
}

/// Book c10_06 (walkthrough item 4): `if x.len() > y.len() { x } else { y }`
/// on one line returns x on the If path and y on the Else path, both on that
/// row. Drawn at the row's centre, the two arrows to the caller read as two
/// values returned together. Each arm's arrow goes on its own sub-row: the
/// If arm's on the row's line, the Else arm's one lane below (the track a
/// second arrow of a bundle takes), within the row's height. Only an
/// `if`/`else` that forks on the row, whose two arms are both on that row
/// and both return (by `return_paths`' legs, the MIR paths). Where such
/// conditionals nest on the row (`if a { x } else if b { y } else { z }`),
/// the one whose arms hold the most of these returns, the outer, decides:
/// y and z are both its Else arm's. Returns each such arrow's track, by id.
fn one_line_arm_returns(body: &SingleBody, return_arms: &[(usize, usize, Leg)]) -> BTreeMap<usize, i64> {
    let mut by_branch: BTreeMap<(usize, &BranchId), BTreeMap<usize, BTreeSet<usize>>> = BTreeMap::new();
    for (id, row, leg) in return_arms {
        for (branch, arm) in &leg.0 {
            by_branch.entry((*row, branch)).or_default().entry(*arm).or_default().insert(*id);
        }
    }
    // (Each arrow's track from the qualifying conditional with the most
    // returns, and that count.)
    let mut tracks: BTreeMap<usize, (usize, i64)> = BTreeMap::new();
    for ((row, branch), arms) in by_branch {
        let Some(labels) = body.arm_labels.get(branch).filter(|l| l.len() == 2 && l[1] == "Else") else { continue };
        let forks_here = body.model.branch_rows.get(branch).is_some_and(|(fork, _)| *fork == Some(row));
        let one_line = (0..2).all(|arm| body.model.arm_rows.get(&(branch.clone(), arm)) == Some(&(row, row)));
        if !forks_here || !one_line || arms.len() != 2 {
            continue;
        }
        let size: usize = arms.values().map(BTreeSet::len).sum();
        for (arm, ids) in arms {
            let track = i64::from(labels.get(arm).is_some_and(|l| l == "Else"));
            for id in ids {
                if tracks.get(&id).is_none_or(|&(best, _)| size > best) {
                    tracks.insert(id, (size, track));
                }
            }
        }
    }
    tracks.into_iter().map(|(id, (_, track))| (id, track)).collect()
}

/// One drawn arrow can coalesce alternatives (`A(x) | B(x)`) or several
/// transfers. Name the payload only when all occurrences agree; otherwise
/// keep the true generic partial-transfer clause.
fn payload_source_phrase(body: &SingleBody, arrow: &Arrow) -> Option<PlacePhrase> {
    let labels: BTreeSet<PlacePhrase> = body.model.arrow_records.iter().filter(|r| &r.arrow == arrow)
        .map(|r| r.payload_label.clone()).collect::<Option<_>>()?;
    (labels.len() == 1).then(|| labels.into_iter().next()).flatten()
}

/// D13 presentation of protocol tags established at MIR call occurrences.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// (`Pattern`, CR16: the comparison MIR makes for a string literal pattern,
/// `"a" => …`, MIR's `CallSource::MatchCmp`; the student wrote no call.)
enum Protocol { ForLoop, Call, Try, Index, Deref, Pattern }

/// D19/D52: the construct an operator's or a protocol's call is, as the
/// student wrote it: "the indexing `v[0]`", "the dereference `*b`", "the
/// comparison `a == b`", "the expression `a + b`".
fn construct_words(method: &str, expression: &str) -> String {
    match method {
        "index" | "index_mut" => format!("the indexing `{expression}`"),
        "deref" | "deref_mut" => format!("the dereference `{expression}`"),
        _ => crate::facts::draw_model::operator_phrase(method, expression),
    }
}

impl Protocol {
    /// D13: the model's tag (`ArrowRecord::protocol`, `from_protocol`).
    fn from_tag(tag: Option<&str>) -> Option<Protocol> {
        match tag? {
            "for-loop" => Some(Protocol::ForLoop),
            "try" => Some(Protocol::Try),
            "closure-call" => Some(Protocol::Call),
            "deref" => Some(Protocol::Deref),
            "index" => Some(Protocol::Index),
            "pattern" => Some(Protocol::Pattern),
            _ => None,
        }
    }
}

/// Adapt the old sentence-template arguments from the MIR type. This
/// copy is local to the single renderer; it never changes registrations,
/// the default renderer, or the fact that generic drop glue may run.
fn typed_rap(rap: &ResourceAccessPoint, table: &StateTable, body: &SingleBody, place: Option<&crate::facts::draw_model::PlaceModel>) -> ResourceAccessPoint {
    let places = place.map(|p| body.model.sites.places[p.place_ix.0 as usize].typed.as_slice()).unwrap_or(&[]);
    // (A compiler temporary's place has its own type: no column of the facts names it.)
    let ty = table.place_value_type(body.function, places)
        .or_else(|| place.and_then(|p| body.model.sites.places[p.place_ix.0 as usize].synthetic.as_ref().and_then(|id| body.model.synthetic_types.get(id).copied())));
    let copy = ty.is_some_and(|t| t.copy);
    // A conditional payload needs drop glue even when the current
    // variant carries no resource. Keep that distinct from plain data.
    let plain = !copy && !ty.is_some_and(|t| t.needs_drop);
    let conditional = ty.is_some_and(|t| t.needs_drop && !t.resource);
    let mut out = rap.clone();
    match &mut out {
        ResourceAccessPoint::Owner(o) => { o.is_copy = copy; o.is_plain_value = plain; o.conditional_payload = conditional; }
        ResourceAccessPoint::Struct(o) => { o.is_copy = copy; o.is_plain_value = plain; o.conditional_payload = conditional; }
        ResourceAccessPoint::StaticRef(r) => { r.pointee_copy = !ty.and_then(|t| t.referent_resource).unwrap_or(false); }
        ResourceAccessPoint::MutRef(r) => { r.pointee_copy = !ty.and_then(|t| t.referent_resource).unwrap_or(false); }
        _ => {}
    }
    out
}

/// Compiler places already assigned by column registration. Holder consumers
/// receive these places; display labels never become loan identities.
pub(super) fn registered_places(vd: &VisualizationData, def: rustc_hir::def_id::DefId, rap: &ResourceAccessPoint) -> Vec<PlaceId> {
    let _ = def; // The column hash is already registered within this compiler body.
    vd.column_places.get(rap.hash()).cloned().unwrap_or_default()
}

/// Column metadata index per compiler body for `titles::ColumnIndex`
/// (registered columns only; never reads `vd.timelines` history).
struct BodyColumns<'a> {
    columns: BTreeMap<((u32, u32), PlaceId), &'a ResourceAccessPoint>,
    synthetic_columns: std::collections::HashMap<(rustc_hir::def_id::DefId, PlaceId), &'a ResourceAccessPoint>,
    statics: std::collections::HashMap<(rustc_hir::def_id::DefId, rustc_hir::def_id::DefId), &'a ResourceAccessPoint>,
    slots: BTreeMap<u64, Vec<PlaceId>>,
}

impl<'a> BodyColumns<'a> {

    fn from_layout(vd: &'a VisualizationData, layout: &BTreeMap<u64, TimelineColumnData>) -> Self {
        Self::build(vd, Some(layout))
    }

    fn build(vd: &'a VisualizationData, layout: Option<&BTreeMap<u64, TimelineColumnData>>) -> Self {
        let mut columns = BTreeMap::new();
        let mut synthetic_columns = std::collections::HashMap::new();
        let mut statics = std::collections::HashMap::new();
        let mut slots = BTreeMap::new();
        let mut temporary_roots = std::collections::HashMap::new();
        for (hash, timeline) in &vd.timelines {
            if layout.is_some_and(|l| !l.contains_key(hash)) { continue; }
            let Some(start) = vd.fn_source_lines.get(hash) else { continue };
            let rap = &timeline.resource_access_point;
            if rap.is_fn() { continue; }
            if let Some(local) = rap.owner_local().filter(|_| rap.is_temporary()) {
                temporary_roots.entry((start.body, local)).and_modify(|root| *root = None).or_insert(Some(rap));
            }
            if let ResourceAccessPoint::Owner(crate::svg_generator::data::Owner { static_def: Some(def), .. }) = rap {
                statics.insert((start.body, *def), rap);
            }
            if let Some(place) = vd.synthetic_places.get(hash) {
                synthetic_columns.insert((start.body, place.clone()), rap);
            }
            let places = registered_places(vd, start.body, rap);
            let body_key = (start.body.krate.as_u32(), start.body.index.as_u32());
            for place in &places {
                columns.insert((body_key, place.clone()), rap);
            }
            slots.insert(*hash, places);
        }
        Self { columns, synthetic_columns, statics, slots, }
    }

    fn column_for_synthetic(&self, body: rustc_hir::def_id::DefId, place: &PlaceId) -> Option<&'a ResourceAccessPoint> {
        self.synthetic_columns.get(&(body, place.clone())).copied()
    }

    fn column_for_static(&self, body: rustc_hir::def_id::DefId, def: rustc_hir::def_id::DefId) -> Option<&'a ResourceAccessPoint> {
        self.statics.get(&(body, def)).copied()
    }

    fn body_places(&self, body: rustc_hir::def_id::DefId) -> Vec<(PlaceId, &'a ResourceAccessPoint)> {
        let body_key = (body.krate.as_u32(), body.index.as_u32());
        let mut out: Vec<_> = self.columns.iter()
            .filter(|((b, _), _)| *b == body_key)
            .map(|((_, p), &r)| (p.clone(), r))
            .collect();
        out.sort_by(|(p1, r1), (p2, r2)| r1.name().cmp(r2.name()).then_with(|| p1.cmp(p2)));
        out
    }
}

impl ColumnIndex for BodyColumns<'_> {
    fn places(&self, _body: rustc_hir::def_id::DefId, rap: &ResourceAccessPoint) -> Vec<PlaceId> {
        self.slots.get(rap.hash()).cloned().unwrap_or_default()
    }
    fn column_for_place(&self, body: rustc_hir::def_id::DefId, place: &PlaceId) -> Option<&ResourceAccessPoint> {
        self.columns.get(&((body.krate.as_u32(), body.index.as_u32()), place.clone())).copied()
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

/// lfQ (R7): the function node of a closure written where it is called.
const INLINE_CLOSURE: &str = "the inline closure";

/// The dot events after which a column holds nothing more to state (the
/// invariant checker's `END`, `PASS_END` and temporary drops).
const COLUMN_ENDS: &[&str] = &[
    "move", "owner_go_out_of_scope", "ref_go_out_of_scope", "manually_drop_by_hand", "loop_exit_move", "or_alt_move",
    "closure_call", "loop_iterator_drop", "owner_drop_unless_returned", "loop_end", "tuple_temp_drop", "temporary_drop", "dead_else_note",
];

#[derive(Clone)]
/// Pending dot collected across all columns so `titles::apply_approx_notes`
/// attaches loop one-pass notes and other `ApproxNote`s before SVG emission.
struct SingleDot {
    // The separate terminal within the same pointer target.
    exit_junction: Option<(i64, i64)>,
    /// The body and the place (its MIR locals) the dot is of: the
    /// model's identity, not a first line or a name.
    body: rustc_hir::def_id::DefIndex,
    locals: BTreeSet<rustc_middle::mir::Local>,
    /// The MIR locations of the effects it states (`DotEntry::at`).
    at: BTreeSet<rustc_middle::mir::Location>,
    projected_access: bool,
    hash: u64,
    x: i64,
    y: i64,
    owner_key: i64,
    is_member: bool,
    var: String,
    row: usize,
    events: Vec<&'static str>,
    lines: Vec<String>,
    /// Each line's `LineKey` (`ordered_lines`).
    keys: Vec<Option<LineKey>>,
    /// S4: structured exit & drop metadata parallel to `lines`.
    metas: Vec<LineMeta>,
    drop: Falls,
    notes: Vec<titles::DotNote>,
    /// Its row is in a region that never runs (N2): it describes the
    /// checked path only.
    dead: bool,
    /// Task A: what the dot stands for (`MarkIdentity`).
    identity: MarkIdentity,
    /// The mark it draws, where the lines come from the graph.
    mark: Option<crate::facts::marks::Mark>,
}

// The SVG pass coalesces coincident copies of a mark. A neighbour's
// explanatory clause must reach each copy or their titles would diverge.
/// agg2 (D82.2): what the code does to each `static` it uses, from MIR:
/// a place reached through the static's address (rustc's static identity,
/// `check_static_ptr`) is read (copied), written (with the old value's
/// drop, a `Drop` of it), or borrowed (into a binding, or passed to a
/// call), and a static's address passed to a call is a shared borrow of
/// it. Statics have no lifetime column.
#[derive(Debug, Clone)]
struct StaticStatement {
    row: usize,
    item: rustc_hir::def_id::DefId,
    name: String,
    text: String,
    holder: Option<rustc_middle::mir::Local>,
}

fn static_statements<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> Vec<StaticStatement> {
    use rustc_middle::mir::{Local, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
    // (The static a local holds the address of: `_2 = const {alloc: &T}`.)
    let address = |local: Local| -> Option<rustc_hir::def_id::DefId> {
        body.basic_blocks.iter().flat_map(|d| &d.statements).find_map(|st| match &st.kind {
            StatementKind::Assign(a) if a.0.as_local() == Some(local) => match &a.1 {
                Rvalue::Use(Operand::Constant(c)) => c.check_static_ptr(tcx),
                _ => None,
            },
            _ => None,
        })
    };
    let through = |place: &Place<'tcx>| (place.projection.first() == Some(&ProjectionElem::Deref)).then(|| address(place.local)).flatten();
    let name = |def: rustc_hir::def_id::DefId| tcx.item_name(def).to_string();
    let line = |span: rustc_span::Span| tcx.row_of(span.source_callsite()).0;
    let styled = |n: &str| styled_name_html(n);
    let noun = |ty: rustc_middle::ty::Ty<'tcx>| if crate::facts::value_flow::always_needs_drop(tcx, ty, body.typing_env(tcx)) { "resource" } else { "value" };
    let user = |local: Local| body.local_decls[local].is_user_variable();
    let label = |local: Local| body.var_debug_info.iter().find_map(|v| match v.value {
        rustc_middle::mir::VarDebugInfoContents::Place(p) if p.as_local() == Some(local) => Some(v.name.to_string()),
        _ => None,
    });
    // (The call a temporary is passed to, one the student wrote.)
    let callee_of = |local: Local| body.basic_blocks.iter().find_map(|d| match &d.terminator().kind {
        TerminatorKind::Call { func, args, fn_span, .. } if !fn_span.from_expansion()
            && args.iter().any(|a| a.node.place().is_some_and(|p| p.local == local && p.projection.is_empty())) =>
            crate::facts::draw_model::callee_name(tcx, func, *fn_span),
        _ => None,
    });
    // (The binding a temporary reference goes on into, `r = &mut (*_3)`.)
    let holder_of = |local: Local| body.basic_blocks.iter().flat_map(|d| &d.statements).find_map(|st| match &st.kind {
        StatementKind::Assign(a) if user(a.0.local) && a.0.projection.is_empty() => match &a.1 {
            Rvalue::Ref(_, _, p) if p.local == local && p.projection.as_slice() == [ProjectionElem::Deref] => Some(a.0.local),
            Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) if p.as_local() == Some(local) => Some(a.0.local),
            _ => None,
        },
        _ => None,
    });
    // (txfix28 C069: what a copy reads, the static's whole value or a
    // part of it, `ORIGIN.x` (MIR `copy ((*_1).0: i32)`), an element,
    // `PRIMES[0]` (`copy (*_1)[_2]`), by the place's projection.)
    let copied_part = |p: &Place<'tcx>, def: rustc_hir::def_id::DefId| -> String {
        let mut path = name(def);
        let mut element = false;
        for j in 1..p.projection.len() {
            let base = Place::ty_from(p.local, &p.projection[..j], body, tcx).ty;
            match p.projection[j] {
                ProjectionElem::Field(f, _) if !element => match base.kind() {
                    rustc_middle::ty::Adt(adt, _) if adt.is_struct() => path = format!("{path}.{}", adt.non_enum_variant().fields[f].name),
                    rustc_middle::ty::Tuple(_) => path = format!("{path}.{}", f.index()),
                    _ => return format!("Part of {}'s value is copied", styled(&name(def))),
                },
                ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. } if !element => element = true,
                _ => return format!("Part of {}'s value is copied", styled(&name(def))),
            }
        }
        match (p.projection.len(), element) {
            (1, _) => format!("{}'s value is copied", styled(&name(def))),
            (_, true) => format!("An element of {} is copied", styled(&path)),
            _ => format!("{} is copied", styled(&path)),
        }
    };
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum StaticKind { Held(Local), Other, PlainAssign, Reassign }
    let mut out: Vec<(usize, rustc_hir::def_id::DefId, String, StaticKind)> = Vec::new();
    let mut push = |row: usize, n: rustc_hir::def_id::DefId, text: String, kind: StaticKind| {
        if !out.iter().any(|(r, s, t, _)| *r == row && *s == n && *t == text) { out.push((row, n, text, kind)); }
    };
    for data in body.basic_blocks.iter() {
        // (A write's old value dropped first: `LOG = v` drops LOG's `Vec`.)
        let mut dropped: Option<rustc_hir::def_id::DefId> = None;
        for st in &data.statements {
            let StatementKind::Assign(a) = &st.kind else { continue };
            if st.source_info.span.from_expansion() { continue; }
            let row = line(st.source_info.span);
            let mut reads: Vec<&Place<'tcx>> = Vec::new();
            match &a.1 {
                Rvalue::Use(Operand::Copy(p)) | Rvalue::CopyForDeref(p) => reads.push(p),
                Rvalue::BinaryOp(_, ops) => for op in [&ops.0, &ops.1] { if let Operand::Copy(p) = op { reads.push(p); } },
                Rvalue::UnaryOp(_, Operand::Copy(p)) | Rvalue::Cast(_, Operand::Copy(p), _) => reads.push(p),
                Rvalue::Ref(_, kind, p) => if let Some(def) = through(p) {
                    let mutable = matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. });
                    // (D34, STATIC.F1: no loan keeps a static borrowed; the
                    // reference to it is said, not a borrow.)
                    let kind = if mutable { "mutable" } else { "shared" };
                    let held = if user(a.0.local) && a.0.projection.is_empty() { Some(a.0.local) } else { holder_of(a.0.local) };
                    if let Some((local, by)) = held.and_then(|l| Some((l, label(l)?))) {
                        push(row, def, format!("{} holds a {kind} reference to {}", styled(&by), styled(&name(def))), StaticKind::Held(local));
                    } else if let Some(callee) = callee_of(a.0.local) {
                        push(row, def, format!("A {kind} reference to {} is passed to {}", styled(&name(def)), styled(&callee)), StaticKind::Other);
                    }
                },
                _ => {}
            }
            // (A copy into a binding, `let n = COUNT;`, is its transfer's,
            // stated with the static.)
            for p in reads.into_iter().filter(|_| !(user(a.0.local) && a.0.projection.is_empty())) {
                if let Some(def) = through(p) { push(row, def, copied_part(p, def), StaticKind::Other); }
            }
            if let Some(def) = through(&a.0) {
                let n = name(def);
                let (text, kind) = if dropped == Some(def) {
                    let note = crate::ty_notes::drop_note(tcx, rustc_middle::ty::TypingEnv::post_analysis(tcx, body.source.def_id()), a.0.ty(body, tcx).ty);
                    (format!("{} acquires ownership of a new resource; its previous resource{} is dropped{}", styled(&n), note.holds, note.after), StaticKind::Reassign)
                } else { (format!("{} is assigned a new {}", styled(&n), noun(a.0.ty(body, tcx).ty)), StaticKind::PlainAssign) };
                push(row, def, text, kind);
            }
            dropped = None;
        }
        match &data.terminator().kind {
            TerminatorKind::Drop { place, .. } => dropped = through(place),
            // (A static's own address passed to a call, `HITS.fetch_add(..)`:
            // a shared borrow of it.)
            TerminatorKind::Call { func, args, fn_span, .. } if !fn_span.from_expansion() => {
                let row = line(*fn_span);
                for arg in args {
                    let Some(p) = arg.node.place().filter(|p| p.projection.is_empty()) else { continue };
                    let Some(def) = address(p.local).filter(|def| !tcx.is_mutable_static(*def)) else { continue };
                    let Some(callee) = crate::facts::draw_model::callee_name(tcx, func, *fn_span) else { continue };
                    push(row, def, format!("A shared reference to {} is passed to {}", styled(&name(def)), styled(&callee)), StaticKind::Other);
                }
            }
            _ => {}
        }
        // (A `Drop` ends its block: the write it replaces opens the next.)
        if let Some(def) = dropped {
            if let TerminatorKind::Drop { target, .. } = data.terminator().kind {
                for st in &body.basic_blocks[target].statements {
                    let StatementKind::Assign(a) = &st.kind else { continue };
                    if through(&a.0) != Some(def) { continue; }
                    let n = name(def);
                    let note = crate::ty_notes::drop_note(tcx, rustc_middle::ty::TypingEnv::post_analysis(tcx, body.source.def_id()), a.0.ty(body, tcx).ty);
                    push(line(st.source_info.span), def, format!("{} acquires ownership of a new resource; its previous resource{} is dropped{}", styled(&n), note.holds, note.after), StaticKind::Reassign);
                }
            }
        }
    }
    // (Each static named once per function: what it is.)
    let mut seen = BTreeSet::new();
    let mut with_clause: Vec<(usize, rustc_hir::def_id::DefId, String, StaticKind)> = Vec::new();
    for (row, n, text, kind) in out {
        let first = seen.insert((n.krate.as_u32(), n.index.as_u32()));
        // (A write whose old value's drop gives it its own clause.)
        if kind == StaticKind::PlainAssign && with_clause.iter().any(|(r, m, _, k)| *r == row && *m == n && *k == StaticKind::Reassign) { continue; }
        let text = if first { format!("{text}. {} is a static: it lives for the whole program and is never dropped", styled(&name(n))) } else { text };
        with_clause.push((row, n, text, kind));
    }
    with_clause.into_iter().map(|(row, item, text, kind)| StaticStatement {
        row, item, name: name(item), text,
        holder: if let StaticKind::Held(l) = kind { Some(l) } else { None },
    }).collect()
}

fn append_drop_note(dots: &mut [SingleDot], index: usize, text: &str, identity: &MarkIdentity, line_key: Option<LineKey>) {
    append_drop_note_meta(dots, index, text, identity, line_key, LineMeta::default());
}

fn append_drop_note_meta(dots: &mut [SingleDot], index: usize, text: &str, identity: &MarkIdentity, line_key: Option<LineKey>, meta: LineMeta) {
    let d = &dots[index];
    let key = (d.body, d.locals.clone(), d.hash, d.row, d.x, d.y);
    let want = rendered_line(text, &meta);
    // (S5d, contract mode only: the note's own effects are what this line
    // states, `data-rv-stmt`; not every line of the dot.)
    let tokens: Vec<String> = Vec::new();
    for d in dots.iter_mut().filter(|d| (d.body, d.locals.clone(), d.hash, d.row, d.x, d.y) == key) {
        match d.lines.iter().enumerate().position(|(i, line)| rendered_line(line, d.metas.get(i).unwrap_or(&LineMeta::default())) == want) {
            // (S5e: a line of the same words states this one's tags too.)
            Some(i) => if !tokens.is_empty() || !meta.tokens.is_empty() {
                if d.metas.len() <= i { d.metas.resize(i + 1, LineMeta::default()); }
                absorb_tokens(&mut d.metas[i].tokens, &tokens);
                d.metas[i].absorb_claims(&meta);
                absorb_tokens(&mut d.metas[i].tokens, &meta.tokens);
            },
            None => {
                let mut meta = meta.clone();
                absorb_tokens(&mut meta.tokens, &tokens);
                d.lines.push(text.to_owned()); d.keys.push(line_key); d.metas.push(meta);
            }
        }
        d.identity.extend(identity);
    }
}

impl SingleDot {
    fn push_note_once(&mut self, note: titles::DotNote) {
        if !self.notes.contains(&note) { self.notes.push(note); }
    }
}

impl titles::ApproxDot for SingleDot {
    fn hash(&self) -> u64 { self.hash }
    fn row(&self) -> usize { self.row }
    fn is_event(&self) -> bool { true }
    fn events(&self) -> &[&'static str] { &self.events }
    fn projected_access(&self) -> bool { self.projected_access }
    fn push_note(&mut self, note: titles::DotNote) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }
}

fn arrow_row(arrow: &Arrow) -> usize {
    match arrow {
        Arrow::Move { row, .. } | Arrow::Copy { row, .. } | Arrow::Borrow { row, .. } | Arrow::Release { row, .. } | Arrow::Return { row, .. } => *row,
    }
}

/// Preserve the figure's presentation order. Compiler identities decide
/// equality and routing; words decide only display order, as they did before
/// endpoint identities were retained.
fn arrow_presentation_cmp(model: &crate::facts::draw_model::BodyModel, a: &Arrow, b: &Arrow) -> std::cmp::Ordering {
    use crate::facts::draw_model::Lender;
    let lender_order = |l: &Lender| match l {
        Lender::Column(Endpoint::Caller) => (0u8, String::new(), 0usize),
        Lender::Column(Endpoint::Temporary(p)) => (3, String::new(), p.local.index()),
        Lender::Column(p) => (1, model.endpoint_wording(p).to_owned(), 0),
        Lender::Deref(p) => (2, model.endpoint_wording(p).to_owned(), 0),
    };
    let ep_order = |e: &Endpoint, as_to: bool| -> String {
        match e {
            Endpoint::Call(_) | Endpoint::CallSite(_) => {
                let name = if e.call_at().and_then(|at| model.calls.get(&at)).is_some_and(|c| c.protocol == Some("index")) {
                    "[]"
                } else {
                    model.endpoint_wording(e)
                };
                if as_to { format!("{name}()") } else { name.to_owned() }
            }
            Endpoint::ClosureCall(_) => format!("closure {}()", model.endpoint_wording(e)),
            Endpoint::Temporary(p) => crate::facts::draw_model::synthetic_name(p),
            Endpoint::Caller => "<return>".to_owned(),
            Endpoint::Scrutinee(k) => match k {
                crate::facts::schema::ScrutineeKind::Match => "<match>".to_owned(),
                crate::facts::schema::ScrutineeKind::IfLet => "<if let>".to_owned(),
                crate::facts::schema::ScrutineeKind::WhileLet => "<while let>".to_owned(),
            },
            Endpoint::Operand(_) => "<operand>".to_owned(),
            _ => model.endpoint_wording(e).to_owned(),
        }
    };
    let tag = |x: &Arrow| match x {
        Arrow::Move { .. } => 0u8,
        Arrow::Copy { .. } => 1,
        Arrow::Borrow { .. } => 2,
        Arrow::Release { .. } => 3,
        Arrow::Return { .. } => 4,
    };
    tag(a).cmp(&tag(b)).then_with(|| match (a, b) {
        (Arrow::Move { from: f1, to: t1, row: r1 }, Arrow::Move { from: f2, to: t2, row: r2 })
        | (Arrow::Copy { from: f1, to: t1, row: r1 }, Arrow::Copy { from: f2, to: t2, row: r2 }) =>
            (ep_order(f1, false), ep_order(t1, true), r1).cmp(&(ep_order(f2, false), ep_order(t2, true), r2)),
        (Arrow::Borrow { lender: l1, holder: h1, kind: k1, row: r1 }, Arrow::Borrow { lender: l2, holder: h2, kind: k2, row: r2 }) =>
            (ep_order(l1, false), ep_order(h1, true), k1, r1).cmp(&(ep_order(l2, false), ep_order(h2, true), k2, r2)),
        (Arrow::Release { holder: h1, lender: l1, loan: n1, row: r1 }, Arrow::Release { holder: h2, lender: l2, loan: n2, row: r2 }) =>
            (h1.as_ref().map(|p| model.endpoint_wording(p)), l1.as_ref().map(lender_order), n1, r1)
                .cmp(&(h2.as_ref().map(|p| model.endpoint_wording(p)), l2.as_ref().map(lender_order), n2, r2)),
        (Arrow::Return { from: f1, row: r1 }, Arrow::Return { from: f2, row: r2 }) =>
            (ep_order(f1, false), r1).cmp(&(ep_order(f2, false), r2)),
        _ => std::cmp::Ordering::Equal,
    })
}

/// Each column's room left and right of its line, in branch-weight
/// units (`layout::extent` of its place's lane tree), for
/// `compute_column_layout`: the tree `SiteLayout` places the lanes with,
/// so the reserved width and the drawn lanes can't drift.
pub(super) fn column_extents( bodies: &[SingleBody]) -> BTreeMap<u64, (i64, i64)> {
    bodies.iter().flat_map(|b| &b.graph.columns).map(|c| (c.drawn.hash, (0, c.drawn.lanes.max(1) as i64 - 1))).collect()
}

/// Preserve display labels in ordinary figures. Where two registered
/// columns anywhere in a figure have the same label, serialize their compiler places
/// separately; a scope marker is presentation metadata, not an identity.
pub(super) fn column_identities(vd: &VisualizationData, bodies: &[SingleBody]) -> BTreeMap<u64, String> {
        let mut labels: BTreeMap<String, Vec<(u64, rustc_hir::def_id::DefId, String)>> = BTreeMap::new();
        for (&hash, timeline) in &vd.timelines {
            let Some(start) = vd.fn_source_lines.get(&hash) else { continue };
            let Some(body) = bodies.iter().find(|body| body.function.body == start.body) else { continue };
            let rap = &timeline.resource_access_point;
            if rap.is_fn() { continue; }
            let static_def = match rap { ResourceAccessPoint::Owner(owner) => owner.static_def, _ => None };
            let key = if let Some(def) = static_def {
                format!("static{}:{}", def.krate.as_u32(), def.index.as_u32())
            } else {
                let ids = body.model.column_place(vd.column_places.get(&hash).map_or(&[], Vec::as_slice), vd.synthetic_places.get(&hash))
                    .map(|(place, _)| body.model.sites.places[place.place_ix.0 as usize].typed.clone())
                    .unwrap_or_else(|| registered_places(vd, start.body, rap));
                if ids.is_empty() { continue; }
                serde_json::to_string(&ids).unwrap()
            };
            labels.entry(crate::expr_visitor_utils::display_text(rap.name())).or_default().push((hash, start.body, key));
        }
        let mut ids: BTreeMap<u64, String> = labels.into_iter().filter(|(_, columns)| columns.len() > 1).flat_map(|(name, mut columns)| {
            columns.sort_by_key(|(hash, body, places)| (body.krate.as_u32(), body.index.as_u32(), places.clone(), *hash));
            // Compact presentation IDs keep the compiler identity in the
            // registration, without embedding JSON delimiters in SVG IDs.
            columns.into_iter().enumerate().map(move |(index, (hash, body, _))|
                (hash, format!("{name}@b{}_p{index}", body.index.as_u32())))
        }).collect();
        // Preserve the readable field hierarchy in serialization. The
        // parent is selected by compiler-place containment, never by the
        // field's spelling; the suffix below is presentation only.
        let mut registered: Vec<_> = vd.timelines.iter().filter_map(|(&hash, timeline)| {
            let body = vd.fn_source_lines.get(&hash)?.body;
            let places = registered_places(vd, body, &timeline.resource_access_point);
            let depth = places.iter().map(|p| p.projection.len()).min()?;
            Some((depth, hash, body, places, crate::expr_visitor_utils::display_text(timeline.resource_access_point.name())))
        }).collect();
        registered.sort_by_key(|(depth, hash, ..)| (*depth, *hash));
        for (depth, hash, body, places, name) in &registered {
            let parent = registered.iter().filter(|(d, _, b, parents, _)| d < depth && b == body
                && places.iter().all(|p| parents.iter().any(|parent| parent.contains(p))))
                .max_by_key(|(d, ..)| d);
            let Some((_, parent_hash, _, _, parent_name)) = parent else { continue };
            let Some(parent_id) = ids.get(parent_hash) else { continue };
            if let Some(suffix) = name.strip_prefix(parent_name).filter(|suffix| suffix.starts_with('.')) {
                ids.insert(*hash, format!("{parent_id}{suffix}"));
            }
        }
        ids
}

/// lfF: the columns the single renderer draws nothing for because the
/// model has no place for them (a `static` the facts don't name, D40.3/D34:
/// `let g = GREETING;` states the static on g's own mark). They get no
/// layout slot and no header: a label over an empty column reads as a
/// variable that exists and does nothing.
pub(super) fn placeless_columns(vd: &VisualizationData, bodies: &[SingleBody]) -> BTreeSet<u64> {
        let drawn: BTreeSet<u64> = bodies.iter().flat_map(|b| &b.graph.columns).filter(|c| !c.drawn.pieces.is_empty() || !c.drawn.dots.is_empty()).map(|c| c.drawn.hash).collect();
        vd.timelines.iter().filter(|(h, t)| !t.resource_access_point.is_fn() && !drawn.contains(h)).map(|(h, _)| *h).collect()
}

/// The model's drawn arrows and dot positions from a side-effect-free pre-pass,
/// used by `timeline_panel::plan_arrow_stack_rows` to compute exact blank-row
/// insertions without running `untangle` or Handlebars rendering.
pub(super) struct PlannedArrows {
    pub(super) events: Vec<(usize, crate::svg_generator::data::GivenArrow)>,
    pub(super) ends: BTreeMap<(usize, u64), i64>,
    pub(super) end_ys: BTreeMap<(usize, u64), i64>,
    pub(super) dots: Vec<(u64, i64, i64, usize)>,
    /// Where a triangle says that a value is dropped.
    pub(super) drops: BTreeSet<(i64, i64)>,
    /// The columns' own lines.
    pub(super) strokes: Vec<((f64, f64), (f64, f64))>,
}

/// Plans the model's drawn arrows and dot positions on the current provisional
/// `vd.rows`, with no SVG output.
pub(super) fn plan_arrows(
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    rctx: &mut RenderCtx,
) -> Option<PlannedArrows> {
    if vd.rows.is_none() {
        return None;
    }
    let mut dummy_output = BTreeMap::new();
    let dummy_registry = Handlebars::new();
    let mut planned = None;
    let bodies = std::rc::Rc::clone(&rctx.bodies);
    render_with(&bodies, &mut dummy_output, vd, layout, &dummy_registry, 0, Some(&mut planned), rctx);
    planned
}

/// Renders every column from its model. Returns `(lowest painted y, updated width)`.
pub(super) fn render(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    let bodies = std::rc::Rc::clone(&rctx.bodies);
    render_with(&bodies, output, vd, layout, registry, width, None, rctx)
}

#[allow(clippy::too_many_arguments)]
fn render_with(
    bodies: &[SingleBody],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    plan_out: Option<&mut Option<PlannedArrows>>,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    render::render_with(bodies, output, vd, layout, registry, width, plan_out, rctx)
}

/// tr2: what a `_` parameter's header note says (`SingleBody::wild_params`):
/// the argument comes from the caller into a parameter that binds no name,
/// so the function never uses it; a reference's loan goes on in the caller
/// at least until the call returns; a value the parameter owns is dropped
/// when the function returns (a parameter, unlike `let _ = x`, takes the
/// argument).
fn wild_params<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, def_id: rustc_span::def_id::LocalDefId, lasts: &str) -> Vec<(usize, String, &'static str)> {
    use rustc_hir::def::DefKind;
    use rustc_middle::ty::TypeVisitableExt;
    if !matches!(tcx.def_kind(def_id), DefKind::Fn | DefKind::AssocFn) { return Vec::new(); }
    let Some(hir) = tcx.hir_maybe_body_owned_by(def_id) else { return Vec::new() };
    let f = format!("`{}`", tcx.item_name(def_id.to_def_id()));
    let env = body.typing_env(tcx);
    hir.params.iter().enumerate().filter(|(_, p)| matches!(p.pat.kind, rustc_hir::PatKind::Wild)).filter_map(|(i, _)| {
        let local = rustc_middle::mir::Local::from_usize(i + 1);
        let ty = tcx.erase_and_anonymize_regions(body.local_decls.get(local)?.ty);
        let (text, event) = if ty.is_ref() {
            (format!("The reference the caller passes for the `_` parameter binds no name: {f} never uses it, and the caller's borrow continues {lasts}"),
                if ty.is_mutable_ptr() { "pass_by_mutable_reference" } else { "pass_by_static_reference" })
        } else if ty.has_param() {
            (format!("The value the caller passes for the `_` parameter goes into a parameter that binds no name: {f} never uses it, and it is dropped when {f} returns"), rv_attrs::MOVE)
        } else if tcx.type_is_copy_modulo_regions(env, ty) {
            (format!("The value the caller passes for the `_` parameter is copied into a parameter that binds no name: {f} never uses it"), "copy")
        } else if ty.needs_drop(tcx, env) {
            (format!("The value the caller passes for the `_` parameter is moved into a parameter that binds no name: {f} never uses it, and it is dropped when {f} returns"), rv_attrs::MOVE)
        } else {
            (format!("The value the caller passes for the `_` parameter is moved into a parameter that binds no name: {f} never uses it"), rv_attrs::MOVE)
        };
        Some((i + 1, with_code_spans(&text), event))
    }).collect()
}

/// A place reached through a static's address: `*_2` with `_2 = const
/// {alloc: &T}`, also through the reborrows and copies MIR stages it in
/// (rustc's static identity, `check_static_ptr`).
fn through_static<'a, 'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, place: rustc_middle::mir::Place<'tcx>,
    assigned: &dyn Fn(rustc_middle::mir::Local) -> Option<&'a rustc_middle::mir::Rvalue<'tcx>>, depth: usize) -> Option<rustc_hir::def_id::DefId> {
    use rustc_middle::mir::{Operand, Rvalue};
    if depth > 8 || place.projection.first() != Some(&rustc_middle::mir::ProjectionElem::Deref) { return None; }
    match assigned(place.local) {
        Some(Rvalue::Use(Operand::Constant(c))) => c.check_static_ptr(tcx),
        Some(Rvalue::Ref(_, _, p)) => through_static(tcx, *p, assigned, depth + 1),
        Some(Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Cast(_, Operand::Copy(p) | Operand::Move(p), _)) if p.projection.is_empty() =>
            through_static(tcx, tcx.mk_place_deref(*p), assigned, depth + 1),
        _ => None,
    }
}

/// agg3 (D83): the static a reference made or passed on by `rvalue`
/// points into (`&PRIMES`, `&ORIGIN.x`, the `&[i32]` cast of `&PRIMES`).
fn static_reference_read<'a, 'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, rvalue: &rustc_middle::mir::Rvalue<'tcx>,
    assigned: &dyn Fn(rustc_middle::mir::Local) -> Option<&'a rustc_middle::mir::Rvalue<'tcx>>) -> Option<rustc_hir::def_id::DefId> {
    use rustc_middle::mir::{Operand, Rvalue};
    match rvalue {
        Rvalue::Ref(_, _, p) => through_static(tcx, *p, assigned, 0),
        Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Cast(_, Operand::Copy(p) | Operand::Move(p), _) if p.projection.is_empty() =>
            through_static(tcx, tcx.mk_place_deref(*p), assigned, 0),
        _ => None,
    }
}

/// agg3 (D83): every store of a reference into a static (`r = &(*_3)` with
/// `_3 = const {alloc: &i32}`), by MIR location: the static's path.
fn static_reference_stores<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> BTreeMap<rustc_middle::mir::Location, String> {
    use rustc_middle::mir::StatementKind;
    let assigned = |local: rustc_middle::mir::Local| body.basic_blocks.iter().flat_map(|data| &data.statements).find_map(|st| match &st.kind {
        StatementKind::Assign(a) if a.0.as_local() == Some(local) => Some(&a.1), _ => None,
    });
    let mut out = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, st) in data.statements.iter().enumerate() {
            let StatementKind::Assign(a) = &st.kind else { continue };
            if !a.0.ty(body, tcx).ty.is_ref() { continue; }
            if let Some(def) = static_reference_read(tcx, &a.1, &assigned) {
                out.insert(rustc_middle::mir::Location { block, statement_index }, tcx.def_path_str(def));
            }
        }
    }
    out
}

/// D58.4: the transfers into an element of the `Vec` a returned `vec!`
/// creates (`SingleBody::vec_elements`), the returned constants
/// (`SingleBody::constant_returns`) and the references to a `static`
/// (`SingleBody::static_references`), by index in the model's transfers:
/// from the producing call's callee, the operand MIR reads, and the
/// static's address that reference is taken through (rustc's static
/// identity, `check_static_ptr`).
fn returned_parts<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>,
    transfers: &[crate::facts::draw_model::transfers::Transfer]) -> (BTreeSet<usize>, BTreeSet<usize>, BTreeSet<usize>) {
    use rustc_middle::mir::{Local, Operand, Rvalue, StatementKind, TerminatorKind, RETURN_PLACE};
    let assigned = |local: Local| body.basic_blocks.iter().flat_map(|data| &data.statements).find_map(|st| match &st.kind {
        StatementKind::Assign(a) if a.0.as_local() == Some(local) => Some(&a.1), _ => None,
    });
    let reads_static = |t: &crate::facts::draw_model::transfers::Transfer| body[t.at.block].statements.get(t.at.statement_index).is_some_and(|s| match &s.kind {
        StatementKind::Assign(a) => match &a.1 {
            // (A field of a returned aggregate: the operand it reads.)
            Rvalue::Aggregate(_, ops) => t.proof.operand.and_then(|o| ops.get(rustc_abi::FieldIdx::from_usize(o)))
                .and_then(Operand::place).is_some_and(|p| p.projection.is_empty() && through_static(tcx, tcx.mk_place_deref(p), &assigned, 0).is_some()),
            rvalue => static_reference_read(tcx, rvalue, &assigned).is_some(),
        },
        _ => false,
    });
    let mut statics = BTreeSet::new();
    let into_vec = |at: &Location| *at == body.terminator_loc(at.block)
        && matches!(&body[at.block].terminator().kind, TerminatorKind::Call { func, .. }
            if func.const_fn_def().is_some_and(|(def, _)| tcx.is_diagnostic_item(rustc_span::Symbol::intern("box_assume_init_into_vec_unsafe"), def)));
    let (mut elements, mut constants) = (BTreeSet::new(), BTreeSet::new());
    for (i, t) in transfers.iter().enumerate() {
        if t.local == RETURN_PLACE && !t.returned && matches!(t.how, "move" | "copy") && t.producer.as_ref().is_some_and(into_vec) {
            elements.insert(i);
        }
        if t.returned {
            let read = body[t.at.block].statements.get(t.at.statement_index).and_then(|s| match &s.kind {
                StatementKind::Assign(a) => match &a.1 {
                    Rvalue::Use(op) => Some(op),
                    Rvalue::Aggregate(_, ops) => t.proof.operand.and_then(|o| ops.get(rustc_abi::FieldIdx::from_usize(o))),
                    _ => None,
                },
                _ => None,
            });
            if matches!(read, Some(Operand::Constant(_))) { constants.insert(i); }
        }
        if t.reference && reads_static(t) { statics.insert(i); }
    }
    (elements, constants, statics)
}

/// D58.4 (G3): for each temporary's drop on the normal path, the words
/// naming the paths it drops something on (`SingleBody::temp_drop_paths`),
/// for its statement on another row's mark, where "On this path" would
/// read as that mark's path:
/// - after a merge that some incoming paths leave nothing to drop on
///   (`BodyFacts::temp_drop_inputs`), the arms of the one branch that tells
///   them apart: "On the `_` arm";
/// - else the arms the drop itself is in, or `""` where it is in none
///   (every path that reaches the row drops it).
///
/// `None` where no branch the student wrote names them.
fn temp_drop_paths(tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts,
    model: &BodyModel, labels: &BTreeMap<BranchId, Vec<String>>, macro_branches: &BTreeSet<BranchId>)
    -> BTreeMap<rustc_middle::mir::Location, Option<String>> {
    use rustc_middle::mir::BasicBlock;
    let drops: Vec<rustc_middle::mir::Location> = model.drop_records.iter()
        .filter(|d| d.temporary && d.route == crate::facts::schema::DropRoute::Normal).map(|d| d.id.occurrence.at).collect();
    if drops.is_empty() { return BTreeMap::new(); }
    // (Each labelled branch's arms: the blocks only that arm reaches.)
    // (Branches by their key, `arm_labels`'.)
    let mut entries: BTreeMap<BranchId, BTreeMap<usize, Vec<BasicBlock>>> = BTreeMap::new();
    let mut hirs: BTreeMap<BranchId, rustc_hir::HirId> = BTreeMap::new();
    for s in &facts.switches {
        let (Some(branch), Some(arm)) = (s.branch, s.arm) else { continue };
        let key = crate::facts::draw_model::branch_key(branch);
        if !labels.contains_key(&key) || macro_branches.contains(&key) { continue; }
        hirs.insert(key.clone(), branch);
        entries.entry(key).or_default().entry(arm).or_default().push(s.edge.successor);
    }
    // (What runs: borrowck's imaginary edges, `FalseEdge`'s from one arm's
    // candidate into the next, are no path.)
    let reach = |from: &[BasicBlock]| {
        let mut seen = BTreeSet::new();
        let mut work = from.to_vec();
        while let Some(b) = work.pop() {
            if body[b].is_cleanup || !seen.insert(b) { continue; }
            work.extend(crate::facts::graph::View::RuntimeNormal.successors(body, b));
        }
        seen
    };
    let mut exclusive: Vec<(BranchId, usize, BTreeSet<BasicBlock>)> = Vec::new();
    for (branch, arms) in &entries {
        let reached: BTreeMap<usize, BTreeSet<BasicBlock>> = arms.iter().map(|(arm, e)| (*arm, reach(e))).collect();
        for (arm, blocks) in &reached {
            let only: BTreeSet<BasicBlock> = blocks.iter().copied().filter(|b| reached.iter().all(|(other, bs)| other == arm || !bs.contains(b))).collect();
            exclusive.push((branch.clone(), *arm, only));
        }
    }
    let arms_of = |block: BasicBlock| -> BTreeSet<(BranchId, usize)> {
        exclusive.iter().filter(|(_, _, only)| only.contains(&block)).map(|(b, a, _)| (b.clone(), *a)).collect()
    };
    let words = |branch: &BranchId, arms: &BTreeSet<usize>| -> Option<String> {
        let names = labels.get(branch)?;
        let named: Vec<&String> = arms.iter().map(|a| names.get(*a)).collect::<Option<_>>()?;
        if named.is_empty() { return None; }
        let is_match = hirs.get(branch).is_some_and(|hir| matches!(tcx.hir_node(*hir), rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(..), .. })));
        // (lfS, R8; D75.4: the failure arm of an `if let` with no `else`
        // written is `arm_labels`' `NO_ELSE_LET_ARM`, which `on_arm_path`
        // says as "If the pattern doesn't match".)
        Some(if is_match {
            with_code_spans(&format!("On the `{}` arm", named.iter().map(|n| n.as_str()).collect::<Vec<_>>().join("` or `")))
        } else {
            let [one] = named.as_slice() else { return None };
            crate::svg_generator::hover_messages::on_arm_path(one, styled_name_html)
        })
    };
    let one_branch = |arms: &BTreeSet<(BranchId, usize)>| -> Option<Option<String>> {
        let branches: BTreeSet<&BranchId> = arms.iter().map(|(b, _)| b).collect();
        match branches.iter().collect::<Vec<_>>().as_slice() {
            [] => Some(None),
            [branch] => Some(words(branch, &arms.iter().map(|(_, a)| *a).collect())),
            _ => None,
        }
    };
    drops.into_iter().map(|at| {
        // (The arms the drop itself is in.)
        let arms_at_drop = arms_of(at.block);
        let mut outer = one_branch(&arms_at_drop);
        // Several failing tests can enter the same else arm. Only
        // qualify a destructor by the tests whose edges reach it.
        if let Some((branch, arm)) = arms_at_drop.first().filter(|_| arms_at_drop.len() == 1) {
            let hir = hirs[branch];
            let tests = crate::facts::draw_model::release_ends::entry_tests(tcx, body, facts,
                crate::facts::SourceArm { branch: hir, index: *arm });
            if !tests.is_empty() {
                let edges: Vec<_> = facts.switches.iter().filter(|s| s.branch == Some(hir) && s.arm == Some(*arm)).collect();
                let reaching: Vec<_> = edges.iter().filter(|s| reach(&[s.edge.successor]).contains(&at.block)).collect();
                if !reaching.is_empty() && reaching.len() < edges.len() {
                    let words: Option<BTreeSet<_>> = reaching.iter().map(|s|
                        tests.iter().find(|(switch, _)| *switch == s.edge.switch).map(|(_, w)| w.as_str())).collect();
                    outer = Some(words.map(|tests| with_code_spans(&format!("If {}",
                        tests.into_iter().collect::<Vec<_>>().join(" or ")))));
                }
            }
        }
        let inputs = facts.temp_drop_inputs.get(&at).map(Vec::as_slice).unwrap_or_default();
        let (dropping, keeping): (Vec<_>, Vec<_>) = inputs.iter().partition(|(_, drops)| *drops);
        let named = if keeping.is_empty() || dropping.is_empty() {
            match outer { Some(None) => Some(String::new()), Some(Some(w)) => Some(w), None => None }
        } else {
            // (The one branch whose arms tell the dropping paths from the others.)
            let arms = |edges: &[&(rustc_middle::mir::Location, bool)]| edges.iter().map(|(from, _)| arms_of(from.block)).collect::<Vec<_>>();
            let (d, k) = (arms(&dropping), arms(&keeping));
            let splits: Vec<&BranchId> = entries.keys().filter(|branch| d.iter().chain(&k).all(|set| set.iter().any(|(b, _)| b == *branch))
                && d.iter().flatten().filter(|(b, _)| b == *branch).all(|da| !k.iter().flatten().any(|ka| ka == da))).collect();
            match (splits.as_slice(), outer) {
                ([branch], Some(None)) => words(branch, &d.iter().flatten().filter(|(b, _)| b == *branch).map(|(_, a)| *a).collect()),
                _ => None,
            }
        };
        (at, named)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_body(index: u32, name: &str) -> crate::facts::effects::BodyId {
        use rustc_hir::def_id::{DefId, DefIndex, LOCAL_CRATE};
        crate::facts::effects::BodyId::new(DefId { krate: LOCAL_CRATE, index: DefIndex::from_u32(index) }, name.to_owned())
    }

    #[test]
    fn body_identity_does_not_depend_on_its_diagnostic_label() {
        assert_eq!(test_body(1, "first"), test_body(1, "renamed"));
        assert_ne!(test_body(1, "value"), test_body(2, "value"));
    }

    #[test]
    fn mark_effects_retain_body_identity() {
        // identity_figure_columns.rs has independent moves of _1 in two
        // bodies. Attribute tokens are body-relative; they cannot be used
        // as the identity of an effect before serialization.
        let effect = |index: u32, name: &str| EffectId {
            body: test_body(index, name),
            occurrence: crate::facts::Occurrence { at: Location::START, exit: None, successor: None },
            slot: crate::facts::effects::EffectSlot::Place(PlaceId {
                local: rustc_middle::mir::Local::from_usize(1), projection: Vec::new(),
            }),
            role: Fx::Move,
        };
        let (first, second) = (effect(1, "first"), effect(2, "second"));
        let mut a = MarkIdentity::default();
        a.effect(first.clone());
        let mut b = MarkIdentity::default();
        b.effect(second.clone());
        a.extend(&b);
        a.extend(&b);
        assert_eq!(a.effects, vec![first, second]);
    }
}
